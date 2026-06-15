// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::fmt::{Debug, Write};
use std::sync::Arc;

use kvm_bindings::*;
use kvm_ioctls::{VcpuExit, VcpuFd};
use serde::{Deserialize, Serialize};
use vm_memory::GuestMemoryRegion;

use super::regs::*;
use super::layout;
use crate::arch::EntryPoint;
use crate::arch::riscv64::kvm::OptionalCapabilities;
use crate::cpu_config::riscv64::custom_cpu_template::VcpuFeatures;
use crate::cpu_config::templates::CpuConfiguration;
use crate::logger::{IncMetric, METRICS, error};
use crate::vcpu::{VcpuConfig, VcpuError};
use crate::vstate::bus::Bus;
use crate::vstate::memory::{Address, GuestMemory, GuestMemoryMmap, GuestRegionType};
use crate::vstate::vcpu::VcpuEmulation;
use crate::vstate::vm::KvmVm;

/// Errors thrown while setting riscv64 registers.
#[derive(Debug, PartialEq, Eq, thiserror::Error, displaydoc::Display)]
pub enum VcpuArchError {
    /// Failed to get register {0}: {1}
    GetOneReg(u64, kvm_ioctls::Error),
    /// Failed to set register {0:#x} to value {1}: {2}
    SetOneReg(u64, String, kvm_ioctls::Error),
    /// Failed to retrieve list of registers: {0}
    GetRegList(kvm_ioctls::Error),
    /// Failed to get multiprocessor state: {0}
    GetMp(kvm_ioctls::Error),
    /// Failed to set multiprocessor state: {0}
    SetMp(kvm_ioctls::Error),
    /// Failed FamStructWrapper operation: {0}
    Fam(vmm_sys_util::fam::Error),
}

/// Extract the Manufacturer ID from the host.
/// Reads the mvendorid value from sysfs.
pub fn get_manufacturer_id_from_host() -> Option<u32> {
    let mvendorid_path = "/sys/devices/system/cpu/cpu0/regs/identification/mvendorid";
    let mvendorid = std::fs::read_to_string(mvendorid_path).ok()?;
    let mvendorid_trimmed = mvendorid.trim_end().trim_start_matches("0x");
    let manufacturer_id = u32::from_str_radix(mvendorid_trimmed, 16).ok()?;
    Some(manufacturer_id >> 24)
}

/// Saves states of registers into `state`.
///
/// # Arguments
///
/// * `ids` - Slice of registers ids to save.
/// * `regs` - Input/Output vector of registers.
pub fn get_registers(
    vcpu_fd: &VcpuFd,
    ids: &[u64],
    regs: &mut Riscv64RegisterVec,
) -> Result<(), VcpuArchError> {
    let mut big_reg = [0_u8; 256];
    for id in ids.iter() {
        let reg_size = vcpu_fd
            .get_one_reg(*id, &mut big_reg)
            .map_err(|e| VcpuArchError::GetOneReg(*id, e))?;
        let reg_ref = Riscv64RegisterRef::new(*id, &big_reg[0..reg_size]);
        regs.push(reg_ref);
    }
    Ok(())
}

/// Errors associated with the wrappers over KVM ioctls.
#[derive(Debug, PartialEq, Eq, thiserror::Error, displaydoc::Display)]
pub enum KvmVcpuError {
    /// Error configuring the vcpu registers: {0}
    ConfigureRegisters(VcpuArchError),
    /// Error creating vcpu: {0}
    CreateVcpu(kvm_ioctls::Error),
    /// Failed to dump CPU configuration: {0}
    DumpCpuConfig(VcpuArchError),
    /// Error applying template: {0}
    ApplyCpuTemplate(VcpuArchError),
    /// Failed to restore the state of the vcpu: {0}
    RestoreState(VcpuArchError),
    /// Failed to save the state of the vcpu: {0}
    SaveState(VcpuArchError),
}

/// Error type for [`KvmVcpu::configure`].
pub type KvmVcpuConfigureError = KvmVcpuError;

/// A wrapper around creating and using a kvm riscv64 vcpu.
#[derive(Debug)]
pub struct KvmVcpu {
    /// Index of vcpu.
    pub index: u8,
    /// KVM vcpu fd.
    pub fd: VcpuFd,
    /// Vcpu peripherals, such as buses.
    pub peripherals: Peripherals,
}

/// Vcpu peripherals
#[derive(Default, Debug)]
pub struct Peripherals {
    /// mmio bus.
    pub mmio_bus: Option<Arc<Bus>>,
}

impl KvmVcpu {
    /// Constructs a new kvm vcpu with arch specific functionality.
    ///
    /// # Arguments
    ///
    /// * `index` - Represents the 0-based CPU index between [0, max vcpus).
    /// * `vm` - The vm to which this vcpu will get attached.
    pub fn new(index: u8, vm: &KvmVm) -> Result<Self, KvmVcpuError> {
        let kvm_vcpu = vm
            .fd()
            .create_vcpu(index.into())
            .map_err(KvmVcpuError::CreateVcpu)?;

        Ok(KvmVcpu {
            index,
            fd: kvm_vcpu,
            peripherals: Default::default(),
        })
    }

    /// Configures a riscv64 specific vcpu for booting Linux.
    ///
    /// # Arguments
    ///
    /// * `guest_mem` - The guest memory used by this microvm.
    /// * `kernel_entry_point` - Specifies the boot protocol and offset from `guest_mem` at which
    ///   the kernel starts.
    /// * `vcpu_config` - The vCPU configuration.
    /// * `optional_capabilities` - Optional KVM capabilities that may influence vcpu configuration.
    pub fn configure(
        &mut self,
        guest_mem: &GuestMemoryMmap,
        kernel_entry_point: EntryPoint,
        vcpu_config: &VcpuConfig,
        optional_capabilities: &OptionalCapabilities,
    ) -> Result<(), KvmVcpuError> {
        for reg in vcpu_config.cpu_config.regs.iter() {
            self.fd.set_one_reg(reg.id, reg.as_slice()).map_err(|err| {
                KvmVcpuError::ApplyCpuTemplate(VcpuArchError::SetOneReg(
                    reg.id,
                    reg.value_str(),
                    err,
                ))
            })?;
        }

        self.setup_boot_regs(
            kernel_entry_point.entry_addr.raw_value(),
            guest_mem,
            optional_capabilities,
        )
        .map_err(KvmVcpuError::ConfigureRegisters)?;

        Ok(())
    }

    /// Initializes a riscv64 specific vcpu for booting Linux.
    ///
    /// On RISC-V, there is no equivalent of KVM_ARM_VCPU_INIT.
    /// vCPU features are controlled via ISA extension registers set through ONE_REG.
    ///
    /// # Arguments
    ///
    /// * `vcpu_features` - List of vcpu features to set (currently unused on riscv64).
    pub fn init(&mut self, _vcpu_features: &[VcpuFeatures]) -> Result<(), KvmVcpuError> {
        // ponytail: RISC-V has no KVM_ARM_VCPU_INIT equivalent.
        // ISA extension features are set via ONE_REG in configure() or cpu_config templates.
        // vcpu_features parameter is kept for API compatibility with aarch64.
        Ok(())
    }

    /// Save the KVM internal state.
    pub fn save_state(&self) -> Result<VcpuState, KvmVcpuError> {
        let mut state = VcpuState {
            mp_state: self.get_mpstate().map_err(KvmVcpuError::SaveState)?,
            ..Default::default()
        };
        self.get_all_registers(&mut state.regs)
            .map_err(KvmVcpuError::SaveState)?;

        Ok(state)
    }

    /// Use provided state to populate KVM internal state.
    pub fn restore_state(&mut self, state: &VcpuState) -> Result<(), KvmVcpuError> {
        for reg in state.regs.iter() {
            self.set_register(reg).map_err(KvmVcpuError::RestoreState)?;
        }
        self.set_mpstate(state.mp_state)
            .map_err(KvmVcpuError::RestoreState)?;

        Ok(())
    }

    /// Dumps CPU configuration.
    pub fn dump_cpu_config(&self) -> Result<CpuConfiguration, KvmVcpuError> {
        let mut regs = Riscv64RegisterVec::default();
        self.get_all_registers(&mut regs)
            .map_err(KvmVcpuError::DumpCpuConfig)?;
        Ok(CpuConfiguration { regs })
    }

    /// Configure relevant boot registers for a given vCPU.
    ///
    /// # Arguments
    ///
    /// * `boot_ip` - Starting instruction pointer.
    /// * `mem` - Reserved DRAM for current VM.
    /// * `optional_capabilities` - which optional capabilities are enabled.
    pub fn setup_boot_regs(
        &self,
        boot_ip: u64,
        mem: &GuestMemoryMmap,
        _optional_capabilities: &OptionalCapabilities,
    ) -> Result<(), VcpuArchError> {
        // Set PC to kernel entry address.
        self.fd
            .set_one_reg(KVM_REG_RISCV_CORE_PC, &boot_ip.to_le_bytes())
            .map_err(|err| {
                VcpuArchError::SetOneReg(KVM_REG_RISCV_CORE_PC, format!("{boot_ip:#x}"), err)
            })?;

        // On RISC-V, a0 = FDT address, a1 = 0.
        let fdt_addr = get_fdt_addr(mem);
        self.fd
            .set_one_reg(KVM_REG_RISCV_CORE_A0, &fdt_addr.to_le_bytes())
            .map_err(|err| {
                VcpuArchError::SetOneReg(KVM_REG_RISCV_CORE_A0, format!("{fdt_addr:#x}"), err)
            })?;

        self.fd
            .set_one_reg(KVM_REG_RISCV_CORE_A1, &0u64.to_le_bytes())
            .map_err(|err| {
                VcpuArchError::SetOneReg(KVM_REG_RISCV_CORE_A1, "0x0".to_string(), err)
            })?;

        // Set privilege mode to S-mode.
        self.fd
            .set_one_reg(KVM_REG_RISCV_CORE_MODE, &(KVM_RISCV_MODE_S as u64).to_le_bytes())
            .map_err(|err| {
                VcpuArchError::SetOneReg(
                    KVM_REG_RISCV_CORE_MODE,
                    format!("{:#x}", KVM_RISCV_MODE_S as u64),
                    err,
                )
            })?;

        Ok(())
    }

    /// Saves the states of all registers into `state`.
    ///
    /// # Arguments
    ///
    /// * `regs` - Input/Output vector of registers.
    pub fn get_all_registers(&self, state: &mut Riscv64RegisterVec) -> Result<(), VcpuArchError> {
        get_registers(&self.fd, &self.get_all_registers_ids()?, state)
    }

    /// Returns all register ids from KVM_GET_REG_LIST.
    pub fn get_all_registers_ids(&self) -> Result<Vec<u64>, VcpuArchError> {
        // Call KVM_GET_REG_LIST to get all registers available to the guest.
        let mut reg_list = RegList::new(500).map_err(VcpuArchError::Fam)?;

        match self.fd.get_reg_list(&mut reg_list) {
            Ok(_) => Ok(reg_list.as_slice().to_vec()),
            Err(e) => match e.errno() {
                libc::E2BIG => {
                    let size: usize = reg_list
                        .as_fam_struct_ref()
                        .n
                        .try_into()
                        .unwrap();
                    reg_list = RegList::new(size).map_err(VcpuArchError::Fam)?;
                    self.fd
                        .get_reg_list(&mut reg_list)
                        .map_err(VcpuArchError::GetRegList)?;

                    Ok(reg_list.as_slice().to_vec())
                }
                _ => Err(VcpuArchError::GetRegList(e)),
            },
        }
    }

    /// Set the state of one register.
    ///
    /// # Arguments
    ///
    /// * `reg` - Register to be set.
    pub fn set_register(&self, reg: Riscv64RegisterRef<'_>) -> Result<(), VcpuArchError> {
        self.fd
            .set_one_reg(reg.id, reg.as_slice())
            .map_err(|e| VcpuArchError::SetOneReg(reg.id, reg.value_str(), e))?;
        Ok(())
    }

    /// Get the multiprocessor state.
    pub fn get_mpstate(&self) -> Result<kvm_mp_state, VcpuArchError> {
        self.fd.get_mp_state().map_err(VcpuArchError::GetMp)
    }

    /// Set the multiprocessor state.
    pub fn set_mpstate(&self, state: kvm_mp_state) -> Result<(), VcpuArchError> {
        self.fd.set_mp_state(state).map_err(VcpuArchError::SetMp)
    }
}

impl Peripherals {
    /// Runs the vCPU in KVM context and handles the kvm exit reason.
    ///
    /// Returns error or enum specifying whether emulation was handled or interrupted.
    pub fn run_arch_emulation(&self, exit: VcpuExit) -> Result<VcpuEmulation, VcpuError> {
        METRICS.vcpu.failures.inc();
        error!("Unexpected exit reason on vcpu run: {:?}", exit);
        Err(VcpuError::UnhandledKvmExit(format!("{:?}", exit)))
    }
}

/// Structure holding VCPU kvm state.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct VcpuState {
    /// Multiprocessing state.
    pub mp_state: kvm_mp_state,
    /// Vcpu registers.
    pub regs: Riscv64RegisterVec,
}

impl Debug for VcpuState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "kvm_mp_state: {:#x}", self.mp_state.mp_state)?;
        for reg in self.regs.iter() {
            writeln!(
                f,
                "{:#x} 0x{}",
                reg.id,
                reg.as_slice()
                    .iter()
                    .rev()
                    .fold(String::new(), |mut output, b| {
                        let _ = write!(output, "{b:x}");
                        output
                    })
            )?;
        }
        Ok(())
    }
}

/// Compute the address where the FDT (device tree blob) is loaded.
/// Placed at the end of DRAM, similar to aarch64 convention.
fn get_fdt_addr(mem: &GuestMemoryMmap) -> u64 {
    let dram_region = mem
        .iter()
        .find(|region| region.region_type == GuestRegionType::Dram)
        .unwrap();

    dram_region
        .last_addr()
        .checked_sub(layout::FDT_MAX_SIZE as u64 - 1)
        .filter(|&addr| mem.address_in_range(addr))
        .map(|addr| addr.raw_value())
        .unwrap_or(layout::DRAM_MEM_START)
}
