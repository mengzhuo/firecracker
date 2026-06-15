// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

/// Module for custom CPU templates
pub mod custom_cpu_template;
/// Module for static CPU templates
pub mod static_cpu_templates;
/// Module with test utils for custom CPU templates
pub mod test_utils;

use super::templates::CustomCpuTemplate;
use crate::Vcpu;
use crate::arch::riscv64::regs::Riscv64RegisterVec;
use crate::arch::riscv64::regs::RegSize;
use crate::arch::riscv64::vcpu::get_registers;

/// Errors thrown while configuring templates.
#[derive(Debug, PartialEq, Eq, thiserror::Error, displaydoc::Display)]
pub enum CpuConfigurationError {
    /// Error reading vcpu registers: {0}
    VcpuGetRegs(crate::arch::riscv64::vcpu::VcpuArchError),
}

/// CPU configuration for riscv64
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CpuConfiguration {
    /// Vector of CPU registers
    pub regs: Riscv64RegisterVec,
}

impl CpuConfiguration {
    /// Create new CpuConfiguration by reading registers from the first vCPU.
    ///
    /// On riscv64, there is no KVM_ARM_VCPU_INIT equivalent.
    /// We read the current register state directly via ONE_REG.
    pub fn new(
        cpu_template: &CustomCpuTemplate,
        vcpus: &mut [Vcpu],
    ) -> Result<Self, CpuConfigurationError> {
        // riscv64: no vcpu init step — read registers directly
        let mut regs = Riscv64RegisterVec::default();
        get_registers(&vcpus[0].kvm_vcpu.fd, &cpu_template.reg_list(), &mut regs)
            .map_err(CpuConfigurationError::VcpuGetRegs)?;
        Ok(CpuConfiguration { regs })
    }

    /// Creates new guest CPU config based on the provided template
    pub fn apply_template(mut self, cpu_template: &CustomCpuTemplate) -> Self {
        for (modifier, mut reg) in cpu_template.reg_modifiers.iter().zip(self.regs.iter_mut()) {
            match reg.size() {
                RegSize::U32 => {
                    reg.set_value(
                        (modifier.bitmap.apply(u128::from(reg.value::<u32, 4>())) & 0xFFFF_FFFF)
                            as u32,
                    );
                }
                RegSize::U64 => {
                    reg.set_value(
                        (modifier.bitmap.apply(u128::from(reg.value::<u64, 8>()))
                            & 0xFFFF_FFFF_FFFF_FFFF) as u64,
                    );
                }
                RegSize::U128 => {
                    reg.set_value(modifier.bitmap.apply(reg.value::<u128, 16>()));
                }
            }
        }
        self
    }

    /// Returns ids of registers that are changed
    /// by this template
    pub fn register_ids(&self) -> Vec<u64> {
        self.regs.iter().map(|reg| reg.id).collect()
    }
}
