// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::borrow::Cow;

use serde::de::Error;
use serde::{Deserialize, Serialize};

use crate::arch::riscv64::regs::RegSize;
use crate::cpu_config::templates::{
    CpuTemplateType, GetCpuTemplate, GetCpuTemplateError, KvmCapability, RegisterValueFilter,
};
use crate::cpu_config::templates_serde::*;

impl GetCpuTemplate for Option<CpuTemplateType> {
    fn get_cpu_template(&self) -> Result<Cow<'_, CustomCpuTemplate>, GetCpuTemplateError> {
        match self {
            Some(template_type) => match template_type {
                CpuTemplateType::Custom(template) => Ok(Cow::Borrowed(template)),
                CpuTemplateType::Static(_) => {
                    // ponytail: No static riscv64 CPU templates yet.
                    // All static templates return the default (empty) template.
                    Ok(Cow::Owned(CustomCpuTemplate::default()))
                }
            },
            None => Ok(Cow::Owned(CustomCpuTemplate::default())),
        }
    }
}

/// Wrapper type containing riscv64 CPU config modifiers.
#[derive(Debug, Default, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomCpuTemplate {
    /// Additional kvm capabilities to check before
    /// configuring vcpus.
    #[serde(default)]
    pub kvm_capabilities: Vec<KvmCapability>,
    /// Modifiers for vcpu features. Not used on riscv64 — kept for compatibility.
    #[serde(default)]
    pub vcpu_features: Vec<VcpuFeatures>,
    /// Modifiers for registers on RISC-V CPUs (ONE_REG IDs).
    #[serde(default)]
    pub reg_modifiers: Vec<RegisterModifier>,
}

impl CustomCpuTemplate {
    /// Get a list of register IDs that are modified by the CPU template.
    pub fn reg_list(&self) -> Vec<u64> {
        self.reg_modifiers
            .iter()
            .map(|modifier| modifier.addr)
            .collect()
    }

    /// Validate the correctness of the template.
    pub fn validate(&self) -> Result<(), serde_json::Error> {
        for modifier in self.reg_modifiers.iter() {
            // RISC-V ONE_REG registers can be 32, 64, or 128 bits.
            // Validate that the bitmap fits within the register size.
            let reg_size = RegSize::U64; // default to 64-bit for riscv64 ONE_REG
            match reg_size {
                RegSize::U32 | RegSize::U64 => {
                    let limit = 2u128.pow(match reg_size {
                        RegSize::U32 => 32u32,
                        _ => 64u32,
                    }) - 1;
                    if limit < modifier.bitmap.value || limit < modifier.bitmap.filter {
                        return Err(serde_json::Error::custom(format!(
                            "Invalid size of bitmap for register {:#x}, should be <= {} bits",
                            modifier.addr,
                            if reg_size == RegSize::U32 { 32 } else { 64 }
                        )));
                    }
                }
                RegSize::U128 => {}
            }
        }
        Ok(())
    }
}

/// Struct for defining vcpu features.
/// On RISC-V, vCPU features are set via ISA extension registers, not kvm_vcpu_init.
#[derive(Debug, Default, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct VcpuFeatures {
    /// Feature identifier (unused on riscv64 — kept for compatibility).
    pub index: u32,
    /// Modifier for the feature value.
    pub bitmap: RegisterValueFilter<u32>,
}

/// Wrapper of a mask defined as a bitmap to apply
/// changes to a given register's value.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, Hash)]
pub struct RegisterModifier {
    /// KVM ONE_REG ID to be bit-mapped.
    #[serde(
        deserialize_with = "deserialize_from_str_u64",
        serialize_with = "serialize_to_hex_str"
    )]
    pub addr: u64,
    /// Bit mapping to be applied as a modifier to the
    /// register's value at the address provided.
    pub bitmap: RegisterValueFilter<u128>,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn test_get_cpu_template_with_no_template() {
        let cpu_template = None::<CpuTemplateType>;
        assert_eq!(
            cpu_template.get_cpu_template().unwrap(),
            Cow::Owned(CustomCpuTemplate::default()),
        );
    }

    #[test]
    fn test_get_cpu_template_with_static_template() {
        let cpu_template = Some(CpuTemplateType::Static(StaticCpuTemplate::None));
        assert_eq!(
            cpu_template.get_cpu_template().unwrap(),
            Cow::Owned(CustomCpuTemplate::default()),
        );
    }
}
