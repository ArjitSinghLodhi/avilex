use avilex::prelude::*;

#[derive(Component)]
struct Position {
    #[allow(dead_code)]
    x: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    First,
    PreUpdate,
}

#[derive(Resource, Default)]
struct ExecutionLog(Vec<Step>);

#[derive(Resource, Default)]
struct RunCounts {
    startup: usize,
    update: usize,
}

fn push_first(mut log: ResMut<ExecutionLog>) {
    log.0.push(Step::First);
}

fn push_pre_update(mut log: ResMut<ExecutionLog>) {
    log.0.push(Step::PreUpdate);
}

fn count_startup(mut counts: ResMut<RunCounts>) {
    counts.startup += 1;
}

fn count_update(mut counts: ResMut<RunCounts>) {
    counts.update += 1;
}

#[test_fork::test]
fn test_update_auto_sorts_schedules_without_explicit_build() {
    let mut app = App::new();

    app.insert_resource(ExecutionLog::default())
        .remove_schedule_order(First, PreUpdate)
        .configure_schedule_order(PreUpdate, First)
        .add_systems(First, push_first)
        .add_systems(PreUpdate, push_pre_update);

    app.update();

    let log = app.world().resource::<ExecutionLog>();
    assert_eq!(log.0, vec![Step::PreUpdate, Step::First]);
}

#[test_fork::test]
fn test_update_without_startup_and_startup_rerun() {
    let mut app = App::new();

    app.insert_resource(RunCounts::default())
        .add_systems(Startup, count_startup)
        .add_systems(Update, count_update);

    app.build();

    app.update();
    assert_eq!(app.world().resource::<RunCounts>().startup, 0);
    assert_eq!(app.world().resource::<RunCounts>().update, 1);

    app.run_startup();
    app.run_startup();
    assert_eq!(app.world().resource::<RunCounts>().startup, 2);
}

#[test_fork::test]
fn test_post_build_modifications_and_reordering() {
    let mut app = App::new();

    app.insert_resource(ExecutionLog::default())
        .add_systems(First, push_first);

    app.build();
    app.update();
    assert_eq!(app.world().resource::<ExecutionLog>().0, vec![Step::First]);

    app.world_mut().resource_mut::<ExecutionLog>().0.clear();
    app.add_systems(PreUpdate, push_pre_update)
        .remove_schedule_order(First, PreUpdate)
        .configure_schedule_order(PreUpdate, First)
        .configure_schedule_order(First, Update);

    app.update();
    assert_eq!(
        app.world().resource::<ExecutionLog>().0,
        vec![Step::PreUpdate, Step::First]
    );
}

#[test_fork::test]
#[should_panic(expected = "AvilexLazyReactivityViolation")]
fn test_unregistered_changed_tracking_accessor_panics() {
    let mut app = App::new();
    app.build();
    let world = app.world();
    let _accessor = world.par_query_accessor::<&Position, Changed<Position>>();
}

#[test_fork::test]
fn test_registered_changed_tracking_accessor_does_not_panic() {
    let mut app = App::new();
    app.register_changed_trackers::<Position>();
    app.build();
    let world = app.world();
    let _accessor = world.par_query_accessor::<&Position, Changed<Position>>();
}

#[test_fork::test]
#[should_panic(expected = "MultipleAppInstancesError")]
fn test_multiple_app_instances_panic() {
    let _app1 = App::new();
    let _app2 = App::new();
}
