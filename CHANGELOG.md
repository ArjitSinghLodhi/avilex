# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com),
and this project adheres to [Semantic Versioning](https://semver.org).

## 0.1.0 - 2026-12-02

### Added
- **Decentralized Schedule Management:** Schedules now own their systems, set registrations, and dirty state, with full CRUD and builder APIs on `App` and `Schedule` plus automatic schedule creation on `add_systems` and `configure_sets`.
- **Dynamic Lifecycle & Incremental Rebuilds:** Systems, schedules, and resources can now be modified dynamically after `App::build` or `App::run_startup`, with incremental schedule re-sorting and ordering removal APIs.
- **Custom Default Executors:** Added `IntoDefaultExecutor` for configuring per-schedule default executors via concrete types or factory closures, made `StartupExecutor` public, and added `#[schedule_label(default_executor)]` shorthand support.
- **Entity Views & Expanded Tuple Support:** Added `EntityRef` and `EntityMut` single-entity views, native `Box<dyn System>` scheduling support, and tuple implementations up to 12 elements for `QueryData` and `PluginGroup`.
- **Documentation & Badges:** Added full public API rustdoc coverage (`#![deny(missing_docs)]`), a crate-level `docs.rs` overview and Quick Start guide, and README badges.

### Changed
- **Dual-Buffer Command Swapping:** Switched command flushing to swap between two `CommandQueue` instances via `std::mem::swap`, minimizing write-lock contention and safely supporting mid-apply command pushing from component hooks.
- **`'static` Archetype & Query Guards:** Wrapped archetype storage in `Arc` so entity and column guards are `'static`, removing `'w` borrow lifetimes from queries, components, and entity views.
- **Safe `NonSend` Resources:** Replaced `NonSend` and `NonSendMut` with `NonSendRes` and `NonSendResMut` backed by safe references instead of raw pointers.
- **Ergonomic Query & Condition Defaults:** Replaced `EmptyQueryFilter` with `()` as the default `QueryFilter`, implemented `Condition<()>` for `Fn() -> bool` closures, and relaxed trait bounds on `run_if`.
- **State Initialization Semantics:** Updated `App::init_state` to preserve an existing `State<T>` resource when already present, while `App::insert_state` overwrites existing state resources.
- **Module & Trait Refinements:** Extracted `ExclusiveWorld` into `ecs::component::hooks::exclusive_world`, moved `ComponentBundle` to `ecs::component`, and standardized crate casing to `Avilex`.
- **Breaking — `ScheduleLabel::default_executor`:** Changed `ScheduleLabel::default_executor` to take `&self` instead of `&mut self`.
- **Breaking — `App::add_schedule`:** Replaced `App::add_schedule` with `App::insert_schedule` and `App::init_schedule`.

### Fixed
- **Hook Deadlock in `BatchSpawnCommandCore`:** Dropped the tracked-components lock before invoking component hooks to prevent deadlocks when hooks trigger immediate structural mutations via `ExclusiveWorld`.
- **`Option<&T>` Query Locking:** Fixed `QueryData` for `Option<&T>` to acquire a shared read guard instead of an exclusive write guard.
- **Nested `App::add_plugins`:** Preserved outer plugin-building state during nested `add_plugins` calls.
- **Idempotent Builds & Chunk Assertions:** Guarded removal-tracker registration across repeated `App::build` calls and added non-zero `chunk_size` assertions in parallel chunk iterators.
- **Safety Cleanup:** Removed unnecessary `unsafe` blocks across column erasure, query fetch initialization, and entity slot allocation.

## 0.0.1 - 2026-11-06
- Initial public release of Avilex on crates.io.