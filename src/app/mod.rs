pub(crate) mod plugin;
use parking_lot::RwLock;
pub use plugin::Plugin;
use rustc_hash::FxHashSet;

use crate::{
    app_impl::plugin::PluginGroup,
    resources::Resource,
    schedule::{
        DefaultSchedulesPlugin, Schedule, ScheduleConstraint, ScheduleLabel,
        schedule_sorter::sort_schedules_impl, schedules_list::Startup,
    },
    states::{States, setup_states_schedules_and_systems},
    system::{
        system_configs_traits::IntoSystemConfigs,
        system_error::{SystemErrorHandler, SystemErrorHandlerFn},
        system_set_traits::IntoSystemSetConfigs,
    },
    world::World,
};
use std::{
    any::TypeId,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::events::{Event, EventBuffer, register_event};
use std::any::type_name;

use crate::{ecs::component::Component, reactivity::removed::register_removal_tracking_buffers};

static APP_INITIALIZED: AtomicBool = AtomicBool::new(false);

pub(crate) static APP_BUILT: RwLock<bool> = RwLock::new(false);

pub(crate) struct ConfigurationContext {
    building_plugins: bool,
    schedules_sorted: bool,
}

impl ConfigurationContext {
    fn new() -> Self {
        Self {
            building_plugins: false,
            schedules_sorted: true,
        }
    }

    fn is_building_plugins(&self) -> bool {
        self.building_plugins
    }

    fn is_schedules_sorted(&self) -> bool {
        self.schedules_sorted
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

type RunnerFn = Box<dyn FnOnce(&mut App) + 'static>;

/// The primary entry point and builder for configuring and executing an Avilex ECS application.
///
/// [`App`] owns the underlying [`World`], manages registered [`Plugin`]s, organizes [`System`]s
/// into labeled [`Schedule`]s and [`SystemSet`]s, and executes the application lifecycle via its
/// configured runner.
///
/// # Lifecycle & Execution Flow
/// 1. **Construction:** Start with [`App::new`] (which registers [`DefaultSchedulesPlugin`]) or
///    [`App::empty`] for a blank slate. Both include the [`Startup`] schedule by default.
/// 2. **Configuration:** Register systems ([`App::add_systems`]), plugins ([`App::add_plugins`]),
///    resources ([`App::insert_resource`]), events ([`App::init_event`]), states
///    ([`App::init_state`]), schedules ([`App::init_schedule`] / [`App::insert_schedule`]),
///    schedule ordering ([`App::configure_schedule_order`]), system sets
///    ([`App::configure_sets`]), etc.
/// 3. **Building (`build`):** Calling [`App::build`] resolves schedule and system ordering,
///    initializes executors, and registers reactive component removal buffers on the initial build.
///    Schedules and systems can still be modified and re-built afterward.
/// 4. **Startup (`run_startup`):** Calling [`App::run_startup`] executes the [`Startup`] schedule.
///    Call [`App::run_startup`] explicitly when driving the app manually or inside a runner set
///    by [`App::set_runner`] and called by [`App::run`], as [`App::update`] only runs frame schedules.
/// 5. **Execution (`update` / `run`):** Calling [`App::update`] ensures schedules are topologically
///    sorted, runs all frame schedules once in order, flushes queued commands and despawns, and
///    swaps event queues and reactivity states. Calling [`App::run`] delegates to the configured
///    runner (which by default runs `build` -> `run_startup` -> `update`, unless customized via
///    [`App::set_runner`]).
///
/// # Basic Example
/// ```rust
/// use avilex::prelude::*;
///
/// fn main() {
///     App::new()
///         .add_systems(Update, hello_world_system)
///         .run();
/// }
///
/// fn hello_world_system() {
///     println!("Hello, world!");
/// }
/// ```
///
/// [`World`]: crate::ecs::world::World
/// [`Plugin`]: crate::app::plugin::Plugin
/// [`System`]: crate::app::system::System
/// [`Schedule`]: crate::app::schedule::Schedule
/// [`SystemSet`]: crate::app::system::system_set::SystemSet
/// [`App::new`]: Self::new
/// [`DefaultSchedulesPlugin`]: crate::app::schedule::DefaultSchedulesPlugin
/// [`Startup`]: crate::app::schedule::Startup
/// [`App::empty`]: Self::empty
/// [`App::add_systems`]: Self::add_systems
/// [`App::add_plugins`]: Self::add_plugins
/// [`App::insert_resource`]: Self::insert_resource
/// [`App::init_event`]: Self::init_event
/// [`App::init_state`]: Self::init_state
/// [`App::init_schedule`]: Self::init_schedule
/// [`App::insert_schedule`]: Self::insert_schedule
/// [`App::configure_schedule_order`]: Self::configure_schedule_order
/// [`App::configure_sets`]: Self::configure_sets
/// [`App::build`]: Self::build
/// [`App::run_startup`]: Self::run_startup
/// [`App::update`]: Self::update
/// [`App::run`]: Self::run
/// [`App::set_runner`]: Self::set_runner
pub struct App {
    world: World,
    registered_plugins: FxHashSet<TypeId>,
    startup_schedule: Schedule,
    schedules: Vec<Schedule>,
    schedule_order_constraints: Vec<ScheduleConstraint>,
    runner_fn: RunnerFn,
    configuration_context: ConfigurationContext,
}

impl App {
    /// Creates a new [`App`] pre-configured with [`DefaultSchedulesPlugin`] and the [`Startup`]
    /// schedule.
    ///
    /// # Panics
    /// Panics if an [`App`] instance has already been created in the current process.
    ///
    /// [`App`]: crate::app::App
    /// [`DefaultSchedulesPlugin`]: crate::app::schedule::DefaultSchedulesPlugin
    /// [`Startup`]: crate::app::schedule::Startup
    pub fn new() -> Self {
        let mut app = Self::empty();
        app.add_plugins(DefaultSchedulesPlugin);
        app
    }

    /// Creates a blank [`App`] with no default frame schedules, containing only [`Startup`].
    ///
    /// # Panics
    /// Panics if an [`App`] instance has already been created in the current process.
    ///
    /// [`App`]: crate::app::App
    /// [`Startup`]: crate::app::schedule::Startup
    pub fn empty() -> Self {
        if APP_INITIALIZED.swap(true, Ordering::SeqCst) {
            panic!(
                "MultipleAppInstancesError\n\
                Ensure you only instantiate exactly one App::new() across your entire binary runtime."
            );
        }

        Self {
            world: World::new(),
            registered_plugins: FxHashSet::default(),
            startup_schedule: Schedule::new(Startup),
            schedules: Vec::new(),
            schedule_order_constraints: Vec::new(),
            runner_fn: Box::new(runner_once),
            configuration_context: ConfigurationContext::new(),
        }
    }

    /// Returns `true` if a frame [`Schedule`] with the given `label` has been added to this [`App`].
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`App`]: crate::app::App
    pub fn contains_schedule(&self, label: &impl ScheduleLabel) -> bool {
        self.schedules
            .iter()
            .any(|schedule| schedule.label().dyn_eq(label))
    }

    /// Initializes a [`States`] machine of type `T` using `T::default()` if one is not already
    /// present, registering its [`State<T>`] and [`NextState<T>`] resources along with transition
    /// systems.
    ///
    /// [`States`]: crate::app::states::States
    /// [`State<T>`]: crate::app::states::State
    /// [`NextState<T>`]: crate::app::states::NextState
    pub fn init_state<T: States + Default>(&mut self) -> &mut Self {
        setup_states_schedules_and_systems(self, T::default(), false);
        self
    }

    /// Inserts a [`States`] machine initialized to `state`, overwriting any existing [`State<T>`]
    /// and [`NextState<T>`] resources and registering its transition systems.
    ///
    /// [`States`]: crate::app::states::States
    /// [`State<T>`]: crate::app::states::State
    /// [`NextState<T>`]: crate::app::states::NextState
    pub fn insert_state<T: States>(&mut self, state: T) -> &mut Self {
        setup_states_schedules_and_systems(self, state, true);
        self
    }
    /// Inserts a new schedule under the provided label, overwriting any existing schedule with the same label.
    pub fn insert_schedule(&mut self, schedule: Schedule) -> &mut Self {
        if schedule.label().dyn_eq(&Startup) {
            self.startup_schedule = schedule;
        } else {
            match self
                .schedules
                .iter()
                .position(|s| s.label().dyn_eq(schedule.label()))
            {
                Some(index) => self.schedules[index] = schedule,
                None => self.schedules.push(schedule),
            }
        }
        self
    }

    /// Initializes an empty `schedule` under the provided `label`, if it does not exist.
    ///
    /// See [`insert_schedule`] to insert an existing schedule.
    ///
    /// [`insert_schedule`]: crate::app::App::insert_schedule
    pub fn init_schedule(&mut self, label: impl ScheduleLabel) -> &mut Self {
        self.edit_schedule(label, |_| {})
    }

    /// Runs function `f` with the [`Schedule`] associated with `label`.
    ///
    /// **Note:** This will create the schedule if it does not already exist.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn edit_schedule(
        &mut self,
        label: impl ScheduleLabel,
        f: impl FnOnce(&mut Schedule),
    ) -> &mut Self {
        if label.dyn_eq(&Startup) {
            f(&mut self.startup_schedule);
        } else {
            match self.schedules.iter().position(|s| s.label().dyn_eq(&label)) {
                Some(index) => f(&mut self.schedules[index]),
                None => {
                    let mut schedule = Schedule::new(label);
                    f(&mut schedule);
                    self.schedules.push(schedule);
                }
            }
        }

        self
    }

    /// Returns a reference to the [`Schedule`] with the provided `label` if it exists.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn get_schedule(&self, label: impl ScheduleLabel) -> Option<&Schedule> {
        if label.dyn_eq(&Startup) {
            Some(&self.startup_schedule)
        } else {
            self.schedules.iter().find(|s| s.label().dyn_eq(&label))
        }
    }

    /// Returns a mutable reference to the [`Schedule`] with the provided `label` if it exists.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn get_schedule_mut(&mut self, label: impl ScheduleLabel) -> Option<&mut Schedule> {
        if label.dyn_eq(&Startup) {
            Some(&mut self.startup_schedule)
        } else {
            self.schedules.iter_mut().find(|s| s.label().dyn_eq(&label))
        }
    }

    /// Configures one or more system sets in `schedule`.
    pub fn configure_sets(
        &mut self,
        schedule: impl ScheduleLabel,
        sets: impl IntoSystemSetConfigs,
    ) -> &mut Self {
        self.edit_schedule(schedule, |schedule| {
            schedule.configure_sets(sets);
        })
    }

    /// Adds a topological ordering constraint requiring schedule `before` to execute prior to
    /// schedule `after` each frame.
    ///
    /// Does nothing if an identical constraint already exists.
    ///
    /// See [`remove_schedule_order`] to remove an existing ordering constraint.
    ///
    /// [`remove_schedule_order`]: crate::app::App::remove_schedule_order
    pub fn configure_schedule_order(
        &mut self,
        before: impl ScheduleLabel,
        after: impl ScheduleLabel,
    ) -> &mut Self {
        let already_exists = self
            .schedule_order_constraints
            .iter()
            .any(|c| c.before.dyn_eq(&before) && c.after.dyn_eq(&after));

        if !already_exists {
            self.schedule_order_constraints.push(ScheduleConstraint {
                before: Box::new(before),
                after: Box::new(after),
            });
            self.configuration_context.schedules_sorted = false;
        }

        self
    }

    /// Removes a topological ordering constraint requiring schedule `before` to execute prior to
    /// schedule `after`.
    ///
    /// Does nothing if the constraint does not exist.
    ///
    /// See [`configure_schedule_order`] to add an ordering constraint.
    ///
    /// [`configure_schedule_order`]: crate::app::App::configure_schedule_order
    pub fn remove_schedule_order(
        &mut self,
        before: impl ScheduleLabel,
        after: impl ScheduleLabel,
    ) -> &mut Self {
        let prev_len = self.schedule_order_constraints.len();
        self.schedule_order_constraints
            .retain(|c| !(c.before.dyn_eq(&before) && c.after.dyn_eq(&after)));

        if self.schedule_order_constraints.len() != prev_len {
            self.configuration_context.schedules_sorted = false;
        }

        self
    }

    /// Removes all topological ordering constraints involving the provided `label`.
    pub fn clear_schedule_order(&mut self, label: impl ScheduleLabel) -> &mut Self {
        let prev_len = self.schedule_order_constraints.len();
        self.schedule_order_constraints
            .retain(|c| !(c.before.dyn_eq(&label) || c.after.dyn_eq(&label)));

        if self.schedule_order_constraints.len() != prev_len {
            self.configuration_context.schedules_sorted = false;
        }

        self
    }

    /// Ensures frame schedules are topologically sorted according to registered constraints.
    ///
    /// # Panics
    ///
    /// Panics if called while building plugins via [`App::add_plugins`] or if registered
    /// schedule ordering constraints contain a cycle or invalid dependency.
    ///
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn ensure_schedules_sorted(&mut self) -> &mut Self {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: Schedules cannot be sorted while building plugins"
            );
        }

        if !self.configuration_context.is_schedules_sorted() {
            self.sort_schedules();
        }
        self
    }

    /// Returns a shared slice of all registered frame [`Schedule`] instances in their current
    /// order.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn schedules(&self) -> &[Schedule] {
        &self.schedules
    }

    /// Returns a mutable slice of all registered frame [`Schedule`] instances in their current
    /// order.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn schedules_mut(&mut self) -> &mut [Schedule] {
        &mut self.schedules
    }

    /// Removes and returns the frame [`Schedule`] with the given `label`, if it exists.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    pub fn remove_schedule(&mut self, label: impl ScheduleLabel) -> Option<Schedule> {
        let index = self
            .schedules
            .iter()
            .position(|s| s.label().dyn_eq(&label))?;

        Some(self.schedules.remove(index))
    }

    /// Returns simultaneous mutable references to the [`Schedule`] with the given `label` and
    /// the underlying [`World`], if the schedule exists.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`World`]: crate::ecs::world::World
    pub fn schedule_and_world_mut(
        &mut self,
        label: impl ScheduleLabel,
    ) -> Option<(&mut Schedule, &mut World)> {
        let Self {
            startup_schedule,
            schedules,
            world,
            ..
        } = self;

        if startup_schedule.label().dyn_eq(&label) {
            return Some((startup_schedule, world));
        }

        schedules
            .iter_mut()
            .find(|s| s.label().dyn_eq(&label))
            .map(|schedule| (schedule, world))
    }

    /// Runs the [`Schedule`] with the given `label` once against the underlying [`World`].
    ///
    /// # Panics
    ///
    /// Panics if called while building plugins via [`App::add_plugins`], if no schedule with
    /// `label` exists, or if sorting frame schedules fails.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`World`]: crate::ecs::world::World
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn run_schedule(&mut self, label: impl ScheduleLabel) -> &mut Self {
        let debug_name = format!("{:?}", label);
        if !self.try_run_schedule(label) {
            panic!(
                "AppLifecycleError\n\
                Details: Schedule `{}` does not exist on this App",
                debug_name
            );
        }
        self
    }

    /// Attempts to run the [`Schedule`] with the given `label` once against the underlying
    /// [`World`].
    ///
    /// Returns `true` if a matching schedule existed and executed, or `false` otherwise.
    ///
    /// # Panics
    ///
    /// Panics if called while building plugins via [`App::add_plugins`] or if sorting frame
    /// schedules fails.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`World`]: crate::ecs::world::World
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn try_run_schedule(&mut self, label: impl ScheduleLabel) -> bool {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: App::try_run_schedule() was called while building plugins"
            );
        }

        if self.startup_schedule.label().dyn_eq(&label) {
            self.startup_schedule.run(&mut self.world);
            return true;
        }

        self.ensure_schedules_sorted();

        let Self {
            schedules, world, ..
        } = self;

        if let Some(schedule) = schedules.iter_mut().find(|s| s.label().dyn_eq(&label)) {
            schedule.run(world);
            true
        } else {
            false
        }
    }

    /// Runs all frame [`Schedule`] instances in topological order, invoking `between`
    /// immediately after each schedule executes.
    ///
    /// # Panics
    ///
    /// Panics if called while building plugins via [`App::add_plugins`] or if sorting frame
    /// schedules fails.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn run_schedules_with<F>(&mut self, mut between: F) -> &mut Self
    where
        F: FnMut(&mut Schedule, &mut World),
    {
        self.ensure_schedules_sorted();

        let Self {
            schedules, world, ..
        } = self;

        for schedule in schedules.iter_mut() {
            schedule.run(world);
            between(schedule, world);
        }

        self
    }

    /// Ensures frame [`Schedule`] instances are topologically sorted and grants simultaneous
    /// mutable access to the ordered frame schedules slice and the underlying [`World`].
    ///
    /// # Panics
    ///
    /// Panics if called while building plugins via [`App::add_plugins`] or if sorting frame
    /// schedules fails.
    ///
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`World`]: crate::ecs::world::World
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn with_schedules_and_world<R, F>(&mut self, f: F) -> R
    where
        F: FnOnce(&mut [Schedule], &mut World) -> R,
    {
        self.ensure_schedules_sorted();

        let Self {
            schedules, world, ..
        } = self;

        f(schedules.as_mut_slice(), world)
    }

    /// Registers one or more systems into `schedule`.
    pub fn add_systems<M>(
        &mut self,
        schedule: impl ScheduleLabel,
        systems: impl IntoSystemConfigs<M>,
    ) -> &mut Self {
        self.edit_schedule(schedule, |schedule| {
            schedule.add_systems(systems);
        })
    }

    /// Adds a [`PluginGroup`] and immediately builds them on this [`App`].
    ///
    /// [`PluginGroup`]: crate::app::plugin::PluginGroup
    /// [`App`]: crate::app::App
    pub fn add_plugins(&mut self, plugins: impl PluginGroup) -> &mut Self {
        let config = self.configuration();
        let already_building = config.building_plugins;
        config.building_plugins = true;
        plugins.build().finish(self);
        if !already_building {
            self.configuration().building_plugins = false;
        }
        self
    }

    /// Returns `true` if a unique [`Plugin`] of type `T` has already been built on this [`App`].
    ///
    /// [`Plugin`]: crate::app::plugin::Plugin
    /// [`App`]: crate::app::App
    pub fn is_plugin_built<T: Plugin>(&self) -> bool {
        self.registered_plugins.contains(&TypeId::of::<T>())
    }

    /// Returns `true` if the [`App`] is currently building plugins through [`App::add_plugins`].
    ///
    /// [`App`]: App
    /// [`App::add_plugins`]: crate::app::App::add_plugins
    pub fn is_building_plugins(&self) -> bool {
        self.configuration_ref().is_building_plugins()
    }

    /// Registers an [`Event`] type `T`, inserting its double-buffered resource
    /// so systems can use [`EventWriter<T>`] and [`EventReader<T>`].
    ///
    /// # Panics
    /// Panics if event type `T` has already been initialized on this [`App`].
    ///
    /// [`Event`]: crate::ecs::events::Event
    /// [`EventWriter<T>`]: crate::ecs::events::EventWriter
    /// [`EventReader<T>`]: crate::ecs::events::EventReader
    /// [`App`]: crate::app::App
    pub fn init_event<T: Event>(&mut self) -> &mut Self {
        if self.world.contains_resource::<EventBuffer<T>>() {
            panic!(
                "EventAlreadyInitializedError\n\
                Name: {}",
                type_name::<T>()
            );
        }
        self.world.insert_resource(EventBuffer::<T>::new());
        register_event::<T>();
        self
    }

    /// Builds the [`App`] by resolving schedule ordering, initializing all registered
    /// [`Schedule`]s, and registering component removal tracking buffers on the initial build.
    ///
    /// See [`Schedule::initialize`] for details on how each schedule's systems, [`SystemSet`]
    /// constraints, condition guard nodes, and rebuild metadata are processed.
    ///
    /// # Panics
    /// Panics if called while building a [`Plugin`] inside [`App::add_plugins`].
    ///
    /// [`App`]: crate::app::App
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`Schedule::initialize`]: crate::app::schedule::Schedule::initialize
    /// [`SystemSet`]: crate::app::system::system_set::SystemSet
    /// [`Plugin`]: crate::app::plugin::Plugin
    /// [`App::add_plugins`]: Self::add_plugins
    pub fn build(&mut self) -> &mut Self {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: App::build() was called while building plugins"
            );
        }
        self.build_everything();
        *APP_BUILT.write() = true;
        self
    }

    /// Executes the [`Startup`] schedule.
    ///
    /// # Panics
    /// Panics if called while building a [`Plugin`] inside [`App::add_plugins`].
    ///
    /// [`Startup`]: crate::app::schedule::Startup
    /// [`Plugin`]: crate::app::plugin::Plugin
    /// [`App::add_plugins`]: Self::add_plugins
    pub fn run_startup(&mut self) -> &mut Self {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: App::run_startup() was called while building plugins"
            );
        }
        self.startup_schedule.run(&mut self.world);
        self
    }

    /// Advances the [`App`] by a single frame: ensures schedules are topologically sorted,
    /// synchronizes frame state, runs all scheduled frame [`Schedule`]s in order, flushes queued
    /// commands and despawns, and swaps event queues and reactivity states.
    ///
    /// Does not execute the [`Startup`] schedule; call [`App::run_startup`] for that.
    ///
    /// # Panics
    /// Panics if called while building a [`Plugin`] inside [`App::add_plugins`].
    ///
    /// [`App`]: crate::app::App
    /// [`Schedule`]: crate::app::schedule::Schedule
    /// [`Startup`]: crate::app::schedule::Startup
    /// [`App::run_startup`]: Self::run_startup
    /// [`Plugin::build`]: crate::app::plugin::Plugin::build
    /// [`App::add_plugins`]: Self::add_plugins
    pub fn update(&mut self) {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: App::update() was called while building plugins"
            );
        }

        if !self.configuration_context.is_schedules_sorted() {
            self.sort_schedules();
        }

        self.world_mut().start_frame_sync();
        for schedule in self.schedules.iter_mut() {
            schedule.run(&mut self.world);
        }
        self.world_mut().apply_queue_commands();
        self.world_mut().apply_despawns();
        self.world_mut().end_of_frame_sync();
    }

    /// Consumes the configured runner callback and executes the [`App`].
    ///
    /// By default, runs a single cycle of [`App::build`], [`App::run_startup`], and
    /// [`App::update`], unless a custom runner was installed via [`App::set_runner`].
    ///
    /// # Panics
    /// Panics if called while building a [`Plugin`] inside [`App::add_plugins`].
    ///
    /// [`App`]: crate::app::App
    /// [`App::build`]: Self::build
    /// [`App::run_startup`]: Self::run_startup
    /// [`App::update`]: Self::update
    /// [`App::set_runner`]: Self::set_runner
    /// [`Plugin::build`]: crate::app::plugin::Plugin::build
    /// [`App::add_plugins`]: Self::add_plugins
    pub fn run(&mut self) {
        if self.is_building_plugins() {
            panic!(
                "AppLifecycleError\n\
                Details: App::run() was called while building plugins"
            );
        }
        let function = std::mem::replace(&mut self.runner_fn, Box::new(runner_once));
        function(self);
    }

    /// Replaces the runner callback invoked by [`App::run`].
    ///
    /// [`App::run`]: Self::run
    pub fn set_runner(&mut self, f: impl FnOnce(&mut App) + 'static) -> &mut Self {
        self.runner_fn = Box::new(f);
        self
    }

    /// Sets the global [`SystemErrorHandlerFn`] callback invoked whenever a system fails or is
    /// skipped during execution.
    ///
    /// Inserts a [`SystemErrorHandler`] resource into the [`World`], overriding
    /// [`default_system_error_handler`].
    ///
    /// [`SystemErrorHandlerFn`]: crate::app::system::system_error::SystemErrorHandlerFn
    /// [`SystemErrorHandler`]: crate::app::system::system_error::SystemErrorHandler
    /// [`World`]: crate::ecs::world::World
    /// [`default_system_error_handler`]: crate::app::system::system_error::default_system_error_handler
    pub fn set_system_error_handler(&mut self, handler: SystemErrorHandlerFn) -> &mut Self {
        self.insert_resource(SystemErrorHandler(handler))
    }

    /// Initializes a thread-safe [`Resource`] of type `T` with its [`Default`] value in the
    /// underlying [`World`] if it does not already exist.
    ///
    /// Delegates to [`World::init_resource`].
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    /// [`World::init_resource`]: crate::ecs::world::World::init_resource
    pub fn init_resource<T: Resource + Send + Sync + Default>(&mut self) -> &mut Self {
        self.world.init_resource::<T>();
        self
    }

    /// Inserts a thread-safe [`Resource`] of type `T` into the [`World`], overwriting any existing
    /// value of the same type.
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    pub fn insert_resource<T: Resource + Send + Sync>(&mut self, resource: T) -> &mut Self {
        self.world.insert_resource(resource);
        self
    }

    /// Removes the thread-safe [`Resource`] of type `T` from the [`World`], if present.
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    pub fn remove_resource<T: Resource + Send + Sync>(&mut self) -> &mut Self {
        self.world.remove_resource::<T>();
        self
    }

    /// Initializes a main-thread (`NonSend`) [`Resource`] of type `T` with its [`Default`] value
    /// in the underlying [`World`] if it does not already exist.
    ///
    /// Unlike [`App::init_resource`], `T` does not need to implement [`Send`] or [`Sync`].
    /// Delegates to [`World::init_non_send_resource`].
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    /// [`App::init_resource`]: Self::init_resource
    /// [`World::init_non_send_resource`]: crate::ecs::world::World::init_non_send_resource
    pub fn init_non_send_resource<T: Resource + Default>(&mut self) -> &mut Self {
        self.world.init_non_send_resource::<T>();
        self
    }

    /// Inserts a main-thread (`NonSend`) [`Resource`] of type `T` into the [`World`], overwriting
    /// any existing value of the same type.
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    pub fn insert_non_send_resource<T: Resource>(&mut self, resource: T) -> &mut Self {
        self.world.insert_non_send_resource(resource);
        self
    }

    /// Removes the main-thread (`NonSend`) [`Resource`] of type `T` from the [`World`], if
    /// present.
    ///
    /// [`Resource`]: crate::ecs::resources::Resource
    /// [`World`]: crate::ecs::world::World
    pub fn remove_non_send_resource<T: Resource>(&mut self) -> &mut Self {
        self.world.remove_non_send_resource::<T>();
        self
    }

    /// Explicitly enables double-buffered change tracking for component `T` on the underlying
    /// [`World`].
    ///
    /// Useful when change tracking is needed dynamically without a scheduled [`Changed<T>`] or
    /// [`ChangedRefMut<T>`] system parameter. See [`reactivity`] for details.
    ///
    /// [`World`]: crate::ecs::world::World
    /// [`Changed<T>`]: crate::ecs::reactivity::changed::Changed
    /// [`ChangedRefMut<T>`]: crate::ecs::reactivity::changed::ChangedRefMut
    /// [`reactivity`]: crate::ecs::reactivity
    pub fn register_changed_trackers<T: Component>(&mut self) -> &mut Self {
        self.world().register_changed_trackers::<T>();
        self
    }

    /// Explicitly enables double-buffered addition tracking for component `T` on the underlying
    /// [`World`].
    ///
    /// Useful when addition tracking is needed dynamically without a scheduled [`Added<T>`] or
    /// [`AddedTracker<T>`] system parameter. See [`reactivity`] for details.
    ///
    /// [`World`]: crate::ecs::world::World
    /// [`Added<T>`]: crate::ecs::reactivity::added::Added
    /// [`AddedTracker<T>`]: crate::ecs::reactivity::added::AddedTracker
    /// [`reactivity`]: crate::ecs::reactivity
    pub fn register_added_trackers<T: Component>(&mut self) -> &mut Self {
        self.world().register_added_trackers::<T>();
        self
    }

    /// Explicitly enables double-buffered removal tracking for component `T` on the underlying
    /// [`World`].
    ///
    /// Useful when removal tracking is needed dynamically without a scheduled
    /// [`RemovedComponents<T>`] system parameter. See [`reactivity`] for details.
    ///
    /// [`World`]: crate::ecs::world::World
    /// [`RemovedComponents<T>`]: crate::ecs::reactivity::removed::RemovedComponents
    /// [`reactivity`]: crate::ecs::reactivity
    pub fn register_removal_trackers<T: Component>(&mut self) -> &mut Self {
        self.world().register_removal_trackers::<T>();
        self
    }

    /// Returns a shared reference to the underlying [`World`].
    ///
    /// [`World`]: crate::ecs::world::World
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Returns a mutable reference to the underlying [`World`].
    ///
    /// [`World`]: crate::ecs::world::World
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    fn configuration(&mut self) -> &mut ConfigurationContext {
        &mut self.configuration_context
    }
    fn configuration_ref(&self) -> &ConfigurationContext {
        &self.configuration_context
    }
}

impl App {
    fn build_everything(&mut self) {
        self.sort_schedules();
        self.configure_schedules();
        if !*APP_BUILT.read() {
            register_removal_tracking_buffers(self.world_mut());
        }
    }

    fn configure_schedules(&mut self) {
        self.startup_schedule.initialize();
        self.schedules
            .iter_mut()
            .for_each(|schedule| schedule.initialize());
    }

    fn sort_schedules(&mut self) {
        self.schedules = sort_schedules_impl(
            std::mem::take(&mut self.schedules),
            &self.schedule_order_constraints,
        );
        self.configuration().schedules_sorted = true;
    }
}

fn runner_once(app: &mut App) {
    app.build();
    app.run_startup();
    app.update();
}
