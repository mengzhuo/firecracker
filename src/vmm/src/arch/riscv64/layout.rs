// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

//      ==== Address map for RISC-V virt platform ====
//
// Based on QEMU RISC-V virt machine memory map.
// DRAM starts at 0x8000_0000 (same as aarch64).
// MMIO devices sit below DRAM in the 0x0010_0000..0x8000_0000 range.
//
// 1024GB   +-------------------------+
//          |      DRAM (above gap)   |
//          ~                         ~
// 256GB    +-------------------------+  <- MMIO64_MEM_START
//          |    64-bit MMIO region   |
// 192GB    +-------------------------+  <- MMIO64_MEM_START + MMIO64_MEM_SIZE
//          |           ...           |
//  32GB    +-------------------------+
//          |      DRAM (low)         |
//   2GB    +-------------------------+  <- DRAM_MEM_START (0x8000_0000)
//          |    MMIO 32-bit region   |
//   1GB    +-------------------------+  <- MMIO32_MEM_START
//          |    UART, RTC, virtio    |
//  16MB    +-------------------------+
//          |       Reserved          |
//   0GB    +-------------------------+

use crate::device_manager::mmio::MMIO_LEN;

/// Start of RAM for RISC-V 64-bit virt platform.
pub const DRAM_MEM_START: u64 = 0x8000_0000; // 2 GiB.
/// The maximum RAM size for RISC-V (Sv39 = 512 GiB address space).
pub const DRAM_MEM_MAX_SIZE: usize = 0x0007_F800_0000; // 510 GiB.

/// Start of RAM for RISC-V 64-bit virt platform.
pub const SYSTEM_MEM_START: u64 = DRAM_MEM_START;

/// Reserved space at start of DRAM for ACPI tables / vmgenid.
/// Kernel is loaded at 2 MiB alignment right after this.
pub const SYSTEM_MEM_SIZE: u64 = 0x20_0000; // 2 MiB.

/// Kernel command line maximum size.
/// Matches aarch64 convention.
pub const CMDLINE_MAX_SIZE: usize = 2048;

/// Maximum size of the device tree blob.
pub const FDT_MAX_SIZE: usize = 0x20_0000; // 2 MiB.

// RISC-V AIA interrupt layout.
// AIA supports up to 2048 interrupt sources per the KVM API.
// KVM maps hwirq to gsi starting at 1, with 0 reserved.

/// First usable GSI for legacy (wire) interrupts on riscv64.
/// AIA gsi 1-63 are reserved for internal use; we start at 64.
pub const GSI_LEGACY_START: u32 = 64;
/// Number of legacy GSIs (wire interrupts)
pub const GSI_LEGACY_NUM: u32 = 32;
/// Last available GSI for legacy interrupts
pub const GSI_LEGACY_END: u32 = GSI_LEGACY_START + GSI_LEGACY_NUM - 1;
/// First GSI used by MSI after legacy GSI
pub const GSI_MSI_START: u32 = GSI_LEGACY_END + 1;
/// The highest available GSI in KVM (KVM_MAX_IRQ_ROUTES=4096)
pub const GSI_MSI_END: u32 = 4095;
/// Number of GSI available for MSI.
pub const GSI_MSI_NUM: u32 = GSI_MSI_END - GSI_MSI_START + 1;

/// The start of the memory area reserved for MMIO 32-bit accesses.
pub const MMIO32_MEM_START: u64 = 0x0010_0000; // 1 MiB.
/// The size of the memory area reserved for MMIO 32-bit accesses.
pub const MMIO32_MEM_SIZE: u64 = DRAM_MEM_START - MMIO32_MEM_START;

// PCIe configuration space — reserve 256 MiB below DRAM for ECAM.
/// Size of MMIO region for PCIe configuration accesses.
pub const PCI_MMCONFIG_SIZE: u64 = 256 << 20;
/// Start of MMIO region for PCIe configuration accesses.
pub const PCI_MMCONFIG_START: u64 = DRAM_MEM_START - PCI_MMCONFIG_SIZE;
/// MMIO space per PCIe segment
pub const PCI_MMIO_CONFIG_SIZE_PER_SEGMENT: u64 = 4096 * 256;

// Device placement in the 32-bit MMIO region.
/// Memory region start for boot device (UART @ 0x1000_0000 in QEMU virt).
/// We use a smaller offset: 0x0010_0000.
pub const BOOT_DEVICE_MEM_START: u64 = MMIO32_MEM_START;
/// Memory region start for RTC device.
pub const RTC_MEM_START: u64 = BOOT_DEVICE_MEM_START + MMIO_LEN;
/// Memory region start for Serial device.
pub const SERIAL_MEM_START: u64 = RTC_MEM_START + MMIO_LEN;

/// Beginning of memory region for device MMIO 32-bit accesses
pub const MEM_32BIT_DEVICES_START: u64 = SERIAL_MEM_START + MMIO_LEN;
/// Size of memory region for device MMIO 32-bit accesses
pub const MEM_32BIT_DEVICES_SIZE: u64 = PCI_MMCONFIG_START - MEM_32BIT_DEVICES_START;

// 64-bit region for MMIO accesses — same as aarch64.
/// The start of the memory area reserved for MMIO 64-bit accesses.
pub const MMIO64_MEM_START: u64 = 256 << 30; // 256 GiB.
/// The size of the memory area reserved for MMIO 64-bit accesses.
pub const MMIO64_MEM_SIZE: u64 = 256 << 30; // 256 GiB.

/// Beginning of memory region for device MMIO 64-bit accesses
pub const MEM_64BIT_DEVICES_START: u64 = MMIO64_MEM_START;
/// Size of memory region for device MMIO 64-bit accesses
pub const MEM_64BIT_DEVICES_SIZE: u64 = MMIO64_MEM_SIZE;
/// First address past the 64-bit MMIO gap
pub const FIRST_ADDR_PAST_64BITS_MMIO: u64 = MMIO64_MEM_START + MMIO64_MEM_SIZE;
/// Size of the memory past 64-bit MMIO gap
pub const PAST_64BITS_MMIO_SIZE: u64 = 512 << 30; // 512 GiB.
