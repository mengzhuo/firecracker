// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use crate::arch::riscv64::regs::{KVM_REG_RISCV_CSR_SSTATUS, KVM_REG_RISCV_CSR_SIE};
use crate::cpu_config::riscv64::custom_cpu_template::RegisterModifier;
use crate::cpu_config::templates::{CustomCpuTemplate, RegisterValueFilter};

/// Test CPU template in JSON format
pub const TEST_TEMPLATE_JSON: &str = r#"{
    "reg_modifiers":  [
        {
            "addr": "0x9000000000030000",
            "bitmap": "0b1xx1"
        },
        {
            "addr": "0x9000000000030001",
            "bitmap": "0b1x00"
        }
    ]
}"#;

/// Test CPU template in JSON format but has an invalid field for the architecture.
pub const TEST_INVALID_TEMPLATE_JSON: &str = r#"{
    "msr_modifiers":  [
        {
            "addr": "0x0AAC",
            "bitmap": "0b1xx1"
        }
    ]
}"#;

/// Builds a sample custom CPU template
pub fn build_test_template() -> CustomCpuTemplate {
    CustomCpuTemplate {
        reg_modifiers: vec![
            RegisterModifier {
                addr: KVM_REG_RISCV_CSR_SSTATUS,
                bitmap: RegisterValueFilter {
                    filter: 0b100010001,
                    value: 0b100000001,
                },
            },
            RegisterModifier {
                addr: KVM_REG_RISCV_CSR_SIE,
                bitmap: RegisterValueFilter {
                    filter: 0b1110,
                    value: 0b0110,
                },
            },
        ],
        ..Default::default()
    }
}
