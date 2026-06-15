// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::Kvm;
use crate::arch::riscv64::aia::{Aia, AiaState};
use crate::vstate::memory::{GuestMemoryExtension, GuestMemoryState};
use crate::vstate::resources::ResourceAllocator;
use crate::vstate::vm::{VmCommon, VmError};

/// Structure representing a riscv64 KVM virtual machine.
#[derive(Debug)]
pub struct KvmVm {
    /// Architecture independent parts of a vm.
    pub common: VmCommon,
    /// On riscv64 we need to keep around the fd obtained by creating the AIA device.
    irqchip_handle: Option<Aia>,
}

/// Error type for [`KvmVm::restore_state`]
#[derive(Debug, PartialEq, Eq, thiserror::Error, displaydoc::Display)]
pub enum KvmVmError {
    /// Error creating the AIA interrupt controller: {0}
    VmCreateAia(crate::arch::riscv64::aia::AiaError),
    /// Failed to save the AIA state: {0}
    SaveAia(crate::arch::riscv64::aia::AiaError),
    /// Failed to restore the AIA state: {0}
    RestoreAia(crate::arch::riscv64::aia::AiaError),
}

impl KvmVm {
    /// Create a new `KvmVm` struct.
    pub fn new(kvm: Kvm) -> Result<KvmVm, VmError> {
        let common = Self::create_common(kvm)?;
        Ok(KvmVm {
            common,
            irqchip_handle: None,
        })
    }

    /// Pre-vCPU creation setup.
    pub fn arch_pre_create_vcpus(&mut self, _: u8) -> Result<(), KvmVmError> {
        Ok(())
    }

    /// Post-vCPU creation setup. Creates AIA device, sets addresses, and finalizes.
    pub fn arch_post_create_vcpus(&mut self, nr_vcpus: u8) -> Result<(), KvmVmError> {
        self.setup_irqchip(nr_vcpus)
    }

    /// Creates the AIA (Advanced Interrupt Architecture) device.
    pub fn setup_irqchip(&mut self, vcpu_count: u8) -> Result<(), KvmVmError> {
        self.irqchip_handle = Some(
            crate::arch::riscv64::aia::create_aia(self.fd(), vcpu_count.into())
                .map_err(KvmVmError::VmCreateAia)?,
        );
        Ok(())
    }

    /// Gets a reference to the irqchip of the VM.
    pub fn get_irqchip(&self) -> &Aia {
        self.irqchip_handle.as_ref().expect("IRQ chip not set")
    }

    /// Saves and returns the KVM VM state.
    pub fn save_state(&self) -> Result<VmState, KvmVmError> {
        Ok(VmState {
            memory: self.common.guest_memory.describe(),
            aia: self
                .get_irqchip()
                .save_device()
                .map_err(KvmVmError::SaveAia)?,
            resource_allocator: self.resource_allocator().clone(),
        })
    }

    /// Restore the KVM VM state.
    pub fn restore_state(&mut self, state: &VmState) -> Result<(), KvmVmError> {
        self.get_irqchip()
            .restore_device(&state.aia)
            .map_err(KvmVmError::RestoreAia)?;
        self.common.resource_allocator = Mutex::new(state.resource_allocator.clone());
        Ok(())
    }
}

/// Structure holding riscv64-specific VM state for snapshot/restore.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct VmState {
    /// Guest memory state
    pub memory: GuestMemoryState,
    /// AIA state.
    pub aia: AiaState,
    /// resource allocator
    pub resource_allocator: ResourceAllocator,
}
