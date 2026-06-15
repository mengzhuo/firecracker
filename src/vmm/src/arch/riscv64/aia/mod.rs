// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use kvm_ioctls::{DeviceFd, VmFd};
use serde::{Deserialize, Serialize};

use super::layout;
use crate::vstate::memory::GuestAddress;

#[derive(Debug)]
pub struct Aia {
    fd: DeviceFd,
    vcpu_count: u64,
    nr_sources: u64,
    nr_ids: u64,
    aplic_addr: GuestAddress,
    imsic_addrs: Vec<GuestAddress>,
}

impl Aia {
    pub fn device_fd(&self) -> &DeviceFd {
        &self.fd
    }

    pub fn vcpu_count(&self) -> u64 {
        self.vcpu_count
    }

    pub fn nr_sources(&self) -> u64 {
        self.nr_sources
    }

    pub fn nr_ids(&self) -> u64 {
        self.nr_ids
    }

    pub fn aplic_addr(&self) -> GuestAddress {
        self.aplic_addr
    }

    pub fn imsic_addrs(&self) -> &[GuestAddress] {
        &self.imsic_addrs
    }

    pub fn save_device(&self) -> Result<AiaState, AiaError> {
        Ok(AiaState {
            vcpu_count: self.vcpu_count,
            nr_sources: self.nr_sources,
            nr_ids: self.nr_ids,
            aplic_addr: self.aplic_addr.0,
            imsic_addrs: self.imsic_addrs.iter().map(|a| a.0).collect(),
        })
    }

    pub fn restore_device(&self, state: &AiaState) -> Result<(), AiaError> {
        if self.vcpu_count != state.vcpu_count {
            return Err(AiaError::InconsistentVcpuCount);
        }
        Ok(())
    }

    fn set_device_attribute(
        fd: &DeviceFd,
        group: u32,
        attr: u64,
        addr: u64,
        flags: u32,
    ) -> Result<(), AiaError> {
        let device_attr = kvm_bindings::kvm_device_attr {
            flags,
            group,
            attr,
            addr,
        };
        fd.set_device_attr(&device_attr)
            .map_err(|e| AiaError::DeviceAttribute(e, group))
    }

    fn create_device(vm: &VmFd, vcpu_count: u64) -> Result<Self, AiaError> {
        let mut aia_device = kvm_bindings::kvm_create_device {
            type_: kvm_bindings::kvm_device_type_KVM_DEV_TYPE_RISCV_AIA,
            fd: 0,
            flags: 0,
        };
        let aia_fd = vm
            .create_device(&mut aia_device)
            .map_err(AiaError::CreateAia)?;
        Ok(Aia {
            fd: aia_fd,
            vcpu_count,
            nr_sources: 0,
            nr_ids: 0,
            aplic_addr: GuestAddress(0),
            imsic_addrs: Vec::new(),
        })
    }

    fn init_device_attributes(aia: &mut Self) -> Result<(), AiaError> {
        let mode: u64 = kvm_bindings::KVM_DEV_RISCV_AIA_MODE_AUTO as u64;
        Self::set_device_attribute(
            &aia.fd,
            kvm_bindings::KVM_DEV_RISCV_AIA_GRP_CONFIG,
            kvm_bindings::KVM_DEV_RISCV_AIA_CONFIG_MODE as u64,
            &mode as *const u64 as u64,
            0,
        )?;

        let nr_ids: u64 = 63;
        Self::set_device_attribute(
            &aia.fd,
            kvm_bindings::KVM_DEV_RISCV_AIA_GRP_CONFIG,
            kvm_bindings::KVM_DEV_RISCV_AIA_CONFIG_IDS as u64,
            &nr_ids as *const u64 as u64,
            0,
        )?;
        aia.nr_ids = nr_ids;

        let nr_sources: u64 = 63;
        Self::set_device_attribute(
            &aia.fd,
            kvm_bindings::KVM_DEV_RISCV_AIA_GRP_CONFIG,
            kvm_bindings::KVM_DEV_RISCV_AIA_CONFIG_SRCS as u64,
            &nr_sources as *const u64 as u64,
            0,
        )?;
        aia.nr_sources = nr_sources;

        // Map APLIC at a 4K-aligned address in the MMIO region.
        // MEM_32BIT_DEVICES_START is already after serial+rtc, so add extra offset for APLIC alignment.
        let aplic_base = (layout::MEM_32BIT_DEVICES_START + 0xFFF) & !0xFFF;
        aia.aplic_addr = GuestAddress(aplic_base);
        let aplic_addr: u64 = aplic_base;
        Self::set_device_attribute(
            &aia.fd,
            kvm_bindings::KVM_DEV_RISCV_AIA_GRP_ADDR,
            kvm_bindings::KVM_DEV_RISCV_AIA_ADDR_APLIC as u64,
            &aplic_addr as *const u64 as u64,
            0,
        )?;

        // Map IMSIC for each vCPU (needs online_vcpus to be non-zero)
        let imsic_size = kvm_bindings::KVM_DEV_RISCV_IMSIC_SIZE as u64;
        for vcpu in 0..aia.vcpu_count {
            let imsic_base = aplic_base
                .checked_add(kvm_bindings::KVM_DEV_RISCV_APLIC_SIZE as u64)
                .and_then(|a| a.checked_add(vcpu * imsic_size))
                .unwrap_or(0);
            let imsic_attr: u64 = 1 + vcpu;
            let imsic_addr: u64 = imsic_base;
            Self::set_device_attribute(
                &aia.fd,
                kvm_bindings::KVM_DEV_RISCV_AIA_GRP_ADDR,
                imsic_attr,
                &imsic_addr as *const u64 as u64,
                0,
            )?;
            aia.imsic_addrs.push(GuestAddress(imsic_base));
        }

        // Finalize the AIA device
        Self::set_device_attribute(
            &aia.fd,
            kvm_bindings::KVM_DEV_RISCV_AIA_GRP_CTRL,
            kvm_bindings::KVM_DEV_RISCV_AIA_CTRL_INIT as u64,
            0,
            0,
        )?;

        Ok(())
    }
}

#[derive(Debug, thiserror::Error, displaydoc::Display, PartialEq, Eq)]
pub enum AiaError {
    /// Error while calling KVM ioctl for setting up the AIA: {0}
    CreateAia(kvm_ioctls::Error),
    /// Error while setting device attributes for the AIA: {0}, group: {1}
    DeviceAttribute(kvm_ioctls::Error, u32),
    /// The number of vCPUs in the AiaState doesn't match the number of vCPUs on the system.
    InconsistentVcpuCount,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiaState {
    pub vcpu_count: u64,
    pub nr_sources: u64,
    pub nr_ids: u64,
    pub aplic_addr: u64,
    pub imsic_addrs: Vec<u64>,
}

pub fn create_aia(vm: &VmFd, vcpu_count: u64) -> Result<Aia, AiaError> {
    let mut aia = Aia::create_device(vm, vcpu_count)?;
    Aia::init_device_attributes(&mut aia)?;
    Ok(aia)
}
