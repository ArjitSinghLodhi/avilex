# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com),
and this project adheres to [Semantic Versioning](https://semver.org).

## 0.2.0 - 2027-01-01

### Added
- **Granular Schedule Execution & Inspection APIs (`App`):** Added `ensure_schedules_sorted`, `schedules`, `schedules_mut`, `remove_schedule`, `schedule_and_world_mut`, `run_schedule`, `try_run_schedule`, `run_schedules_with`, and `with_schedules_and_world` to enable custom runners and fine-grained schedule orchestration.
- **Idempotent Resource Initialization:** Added `World::init_resource`, `World::init_non_send_resource`, `ExclusiveWorld::init_resource`, and `ExclusiveWorld::init_non_send_resource` to initialize default resources only if they are not already present, updating `App` wrappers to delegate directly to `World`.
- **`ExclusiveWorld` Out-of-Band & Hook Helpers:** Expanded `ExclusiveWorld` with `register_component_hooks`, `par_commands`, `par_event_writer`, `par_event_reader`, `par_resource_accessor`, and `par_query_accessor`.
- **Documentation:** Added a `documentation` URL to `Cargo.toml` and featured the `avilex-relay` real-world showcase in `README.md`.

### Changed
- **Idempotent Event Registration:** Changed `App::init_event<T>` to be idempotent—registering and inserting `EventBuffer<T>` only if absent instead of panicking when an event type is already initialized.
- **Synchronization & Visibility Refinements:**
  - Switched `World::apply_queue_commands` to use `upgradable_read` locking to reduce contention.
  - Narrowed visibility of `AccessHashSet` to `pub(crate)` and `App::schedule_order_constraints` to private.
  - Removed `SingleThreadedExecutor::new()` in favor of direct unit struct construction (`SingleThreadedExecutor`).
  - Removed unnecessary `unsafe` markers from `TrackedComponentMeta` function pointers and internal call sites.
  - Updated `World::despawn` to rely on `Entity` drop handling within `ConcurrentBitSet::remove` rather than manually decrementing handle counts.

### Fixed
- **Double Despawn Handle Panic:** Fixed a handle leak/panic in `ConcurrentBitSet` when an entity is scheduled for despawn multiple times in the same frame by only forgetting the `Entity` handle on initial insertion.
- **Component Removal Tracker Registration:** Fixed `World::register_removal_trackers<T>` to register component-specific removal tracking (`register_removal_tracking_comp::<T>()`) rather than only initializing global removal buffers.
- **Lazy Reactivity Lifecycle Guard:** Enforced that component trackers (`Added`, `Changed`, `Removed`) are registered before any entities are spawned (`ENTITIES_SPAWNED`), panicking with `AvilexLazyReactivityViolation` otherwise.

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
