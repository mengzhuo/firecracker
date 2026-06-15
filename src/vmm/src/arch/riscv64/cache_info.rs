// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::io;

#[derive(Debug, thiserror::Error, displaydoc::Display)]
pub enum CacheInfoError {
    /// Failed to read cache information: {0}
    FailedToReadCacheInfo(#[from] io::Error),
}

/// RISC-V does not need cache topology override (no CLIDR equivalent).
#[allow(dead_code)]
pub fn read_cache_config(
    _l1: &mut Vec<()>,
    _non_l1: &mut Vec<()>,
) -> Result<(), CacheInfoError> {
    Ok(())
}
