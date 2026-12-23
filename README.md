# Avilex

[![License](https://img.shields.io/badge/license-MIT%2FApache-blue.svg)](https://github.com/ArjitSinghLodhi/avilex#license)
[![Crates.io](https://img.shields.io/crates/v/avilex.svg)](https://crates.io/crates/avilex)
[![Downloads](https://img.shields.io/crates/d/avilex.svg)](https://crates.io/crates/avilex)
[![Docs](https://docs.rs/avilex/badge.svg)](https://docs.rs/avilex/latest/avilex)

A deterministic, concurrent Entity Component System (ECS) framework written in Rust, engineered for high-performance parallel workloads and out-of-band remote thread execution. 

Avilex provides a complete application pipeline out of the box, combining dense archetype storage with native workflow orchestration tools including component lifecycle hooks, system grouping, and state machines.

---

## Performance & Core Architecture

* **Archetype-Based Storage**  
  Built entirely around a strict structural Archetype architecture. Components are packed into flat, dense tables to maximize CPU cache-line saturation and optimize hardware prefetching loops.
* **Component Lifecycle Hooks**  
  Supports immediate, synchronous lifecycle intercepts (`on_add`, `on_insert`, `on_remove`, `on_discard`) via a `ExclusiveWorld` context. This allows components to natively drive their own side effects, validate state changes, and automate asset or handle cleanup without relying on frame-delayed system query sweeps.
* **Zero-UB Layout Execution**  
  Engineered with memory safety layout guarantees. Core pathways protect against undefined behavior without introducing overhead or sacrificing raw pointer iteration performance.
* **Multi-Threading**  
  Integrates a native Rayon worker pool to automatically chunk, partition, and process archetype arrays concurrently across all available CPU cores.
* **Parallel System Execution**
  Runs systems in parallel natively using Rayon, allowing independent systems to execute simultaneously across multiple threads without manual thread management. It also natively handles thread-unsafe `NonSendRes` systems, automatically routing them to the main thread to ensure safe execution alongside parallel tasks.
* **SystemSets Execution**  
  Groups systems into functional blocks that share operational bounds. Attaching a run condition to a SystemSet evaluates that condition **exactly once** for the entire group, removing the overhead of individual system evaluations.
* **Integrated States Pipeline**  
  Features a built-in Finite State Machine supporting edge-triggered transitions (`entered_state`, `exited_state`) and ongoing execution filters (`in_state`).

---

## Examples

### Basic Usage

```rust
use avilex::prelude::*;

fn main() {
    App::new()
        .add_systems(Update, hello_world_system)
        .run();
}

fn hello_world_system() {
    println!("hello world");
}
```

### Repository Examples

Please refer to the `examples/` directory for full usage blueprints covering core commands, event streams, systems coordination, custom macro derives, and parallel processing layouts.

### Real-World Showcase

* **[`avilex-relay`](https://github.com/ArjitSinghLodhi/avilex-relay)** — A local, privacy-first AI research assistant and multimodal desktop client powered by `avilex`'s concurrent ECS scheduling, out-of-band parallel handles, state machine, and component lifecycle hooks.

---

## Parallel Handles

Avilex isolates out-of-band coordination into thread-safe, thread-clonable handles extracted directly from the application layer. Sourced via `app.world()`, these handles act as detached remotes sent into background tasks, network loops, or worker threads to execute safely outside the main schedule thread.

### Configuration & Capabilities

* **`ParallelCommands`**
  - **Extraction:** Sourced using `world.par_commands()`.
  - **Capabilities:** Invoking `.scope(|cmd| ...)` grants access to standard `Commands`. This allows background threads to safely queue structural mutations (spawning/despawning entities, adding/removing components, and deferring resource swaps) to be flushed during the next apply phase.
* **`ParallelEventWriter<T>` & `ParallelEventReader<T>`**
  - **Extraction:** Sourced using `world.par_event_writer::<T>()` and `world.par_event_reader::<T>()`.
  - **Capabilities:** Invoking `.scope(|writer| ...)` or `.scope(|reader| ...)` lets concurrent background workers read, iterate, or push events synchronously across parallel tasks.
* **`ParallelResourceAccessor<T>`**
  - **Extraction:** Sourced using `world.par_resource_accessor::<T>()`.
  - **Capabilities:** Provides `.scope()`, `.scope_mut()`, `.scope_opt()`, and `.scope_mut_opt()` windows into global values. Supports direct structural management via `.insert_resource()` and `.remove_resource()`, and presence checks via `.is_present()`. Clone-safe.
* **`ParallelQueryAccessor<Q, F>`**
  - **Extraction:** Sourced using `world.par_query_accessor::<Q, F>()`. If the accessor is used to interact with any tracking data (e.g., `Changed<T>`, `Added<T>`, `ChangedRefMut<T>`, `AddedTracker<T>`), it must be either sourced before `app.build()` so the engine can automatically pre-register trackers by itself, or explicitly register trackers using the tracking registerers on `App` or `World` before `app.build()`.
  - **Capabilities:** Opens read/write component data matrix structures (`Q: QueryData`) matching criteria filters (`F: QueryFilter`) for detached processing workers.

---

## Lifecycle Constraints & Safety Invariants

### System Timing & The 3-Frame Buffer Rule
Avilex implements a deterministic, double-buffered tracking infrastructure for all component reactivity (`Added<T>`, `Changed<T>`) and system event broadcast layers. This mechanics operates on a strict, predictable **3-Frame Buffer Timeline** that ensures the system can run infinitely without memory spikes or drifting track footprints.

```text
 [ Frame N: Staging ]      ➔    [ Frame N+1: Visible ]    ➔     [ Frame N+2: Reset ]
Mutations / Sends Occur          Buffers Swapped Globally        Mutation State Cleared
Hidden From Active Queries       Caught Natively By Readers      Space Reclaimed
```

* **Frame N (Staging Phase):** Component changes occur or events are broadcast. The internal trackers capture modifications but hide them from active loops to ensure intra-frame isolation and prevent cascading logic loops.
* **Frame N+1 (Visible Phase):** Double-buffered layouts swap automatically at the frame boundary. In-band systems, dynamic filters (`Changed<T>`, `Added<T>`, `RemovedComponents<T>`), and out-of-band parallel reader handles capture the aggregated dataset cleanly.
* **Frame N+2 (Reset Phase):** Generation metrics overwrite automatically. Track tokens and event spaces are instantly reclaimed by the engine, keeping structural allocation metrics perfectly flat across infinite execution loops.

---

### 32-Bit Generationless Entity Recyclability
Avilex enforces an explicit design invariant: **All cloned entity handles referencing a specific entity must be completely dropped before that entity's queued despawn command is processed.**

* **The Benefit:** By requiring clear lifecycle termination boundaries, Avilex completely eliminates the need for integer generation numbers or tracking ticks inside entity keys. The engine safely packs full entity addresses into a compact **32-bit slot**, minimizing memory consumption and eliminating integer overflow errors during long uptime operations.
* **Handling Cleanup:** The engine will invoke a diagnostic panic during the handle count check phase if a handle leak occurs, displaying a list of component type_names the entity had right before despawning to help you isolate where the handle leak occurred. To satisfy this requirement cleanly, components can implement the `on_remove` lifecycle hook inside the `Component` trait to automatically intercept entity destruction, drop surviving reference clones, and safely decouple interrelated graph nodes before the final structural flush occurs. Be sure to look into the documentation of the `Component` trait and the `on_remove` hook specifically to understand how to structure this lifecycle behavior. Complete verification layouts can be observed directly within the example blueprints inside the `examples/despawn_cleanup` folder.

---

### Component Reactivity Architecture
Avilex uses a demand-driven model for component reactivity to keep untracked data pathways completely unburdened by default.

* **Lazy Tracking Allocations:** Double-buffered tracking queues are not allocated for every component type by default. They are registered and initialized only if a system explicitly requests them (e.g., via `RemovedComponents<T>`, `Changed<T>`, `ChangedRefMut<T>`, `Added<T>`) or a parallel handle (e.g., `ParallelQueryAccessor`) requests it in its parameters before `app.build()`, or they are manually registered through `World` or `App`.
* **Optimized Runtime Pathways:** Component types that are never used in reactive query filters skip frame-boundary memory swaps and tracking management entirely, keeping untracked data paths completely unburdened by default.
* **Automated Static Discovery:** During the conversion into systems before finalizing the `App`, the engine automatically analyzes all system parameters, parameters inside `ParallelQueryAccessor` (when registered before `app.build()`), and `RemovedComponents<T>` parameters. It then auto-registers all necessary trackers by itself without requiring any manual initialization. 

For any tracking data requirements introduced dynamically post-build, explicit tracker registerers are provided on both `App` and `World` to be called before `app.build()`.

---

## License

Avilex is dual-licensed under either the Apache License, Version 2.0 or the MIT license.