/*
 * Copyright 2026 Federico D'Ambrosio
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Query mathematics: step policy, expression expansion, and downsampling.
//!
//! These modules depend on the pure template substitution in
//! [`crate::app::query::template`] and must never depend on variable runtime state.

mod downsample;
mod expand;
mod intervals;
pub(crate) mod template;

pub(crate) use downsample::downsample;
pub(crate) use expand::expand_expr;
pub(crate) use intervals::{
    DEFAULT_SCRAPE_INTERVAL, QueryIntervals, StepPolicy, resolve_step_policy,
};
