use avilex::prelude::*;
use std::thread;

#[derive(Component)]
struct Position {
    x: f32,
    y: f32,
}
#[derive(Component)]
#[allow(dead_code)]
struct Velocity {
    x: f32,
    y: f32,
}

#[derive(Component)]
struct TagA;
#[derive(Component)]
struct TagB;

#[derive(Resource)]
struct ScoreTracker {
    points: i32,
}

fn test_runner_once(app: &mut App) {
    app.build();
    app.run_startup();
    app.update();
}

fn setup_initial_entities(
    commands: Commands,
    mut tracker: ResMut<ScoreTracker>,
    par_commands: ParallelCommands,
) {
    tracker.points = 100;

    commands.spawn((
        Position { x: 10.0, y: 20.0 },
        Velocity { x: 1.0, y: 1.0 },
        TagA,
    ));
    par_commands.scope(|cmd| {
        cmd.spawn((Position { x: 1.0, y: 1.0 }, TagB));
    });
    thread::scope(|s| {
        s.spawn(|| {
            par_commands.scope(|cmd| {
                cmd.spawn((Position { x: 1.0, y: 1.0 }, TagB));
            });
        });
        s.spawn(|| {
            par_commands.scope(|cmd| {
                cmd.spawn((Position { x: 1.0, y: 1.0 }, TagB));
            });
        });
    });
}

fn verify_resource_and_commands(
    tracker: Res<ScoreTracker>,
    query: Query<&Position, With<TagA>>,
    query_b: Query<&Position, With<TagB>>,
) {
    assert_eq!(tracker.points, 100);

    let mut found = false;
    for pos in query.iter() {
        if pos.x == 10.0 && pos.y == 20.0 {
            found = true;
        }
    }
    let mut found_b = 0;

    for pos in query_b.iter() {
        if pos.x == 1.0 && pos.y == 1.0 {
            found_b += 1;
        }
    }
    assert!(found);
    assert_eq!(found_b, 4);
}

fn test_par_commands(commands: Commands, par_commands: ParallelCommands) {
    commands.spawn((
        Position { x: 0.0, y: 0.0 },
        Velocity { x: 0.0, y: 0.0 },
        TagA,
    ));
    std::thread::scope(|s| {
        s.spawn(|| {
            par_commands.scope(|cmd| {
                cmd.spawn((Position { x: -50.0, y: 10.0 }, TagB));
                cmd.spawn((Position { x: -60.0, y: 15.0 }, TagB));
            });
        });
        s.spawn(|| {
            par_commands.scope(|cmd| {
                cmd.spawn((Position { x: 50.0, y: -10.0 }, TagB));
                cmd.spawn((Position { x: 60.0, y: -15.0 }, TagB));
            });
        });
    });
    par_commands.scope(|cmd1| {
        cmd1.spawn((Position { x: 1.0, y: 1.0 }, TagB));
        par_commands.scope(|cmd2| {
            cmd2.spawn((Position { x: 2.0, y: 2.0 }, TagB));
        });
    });
}

#[test_fork::test]
fn test_commands_and_resources() {
    let mut app = App::new();
    app.insert_resource(ScoreTracker { points: 0 })
        .add_systems(Startup, setup_initial_entities)
        .add_systems(Startup, test_par_commands)
        .add_systems(Update, verify_resource_and_commands);

    app.set_runner(test_runner_once);
    app.run();
}

fn spawn_filter_targets(commands: Commands) {
    commands.spawn((Position { x: 1.0, y: 1.0 }, TagA));
    commands.spawn((Position { x: 2.0, y: 2.0 }, TagA));
    commands.spawn((Position { x: 3.0, y: 3.0 }, TagB));
}

fn verify_logical_queries(
    or_query: Query<&Position, Or<(With<TagA>, With<TagB>)>>,
    not_query: Query<&Position, (With<TagA>, Not<With<TagB>>)>,
) {
    let or_count = or_query.filtered_entities();
    assert_eq!(or_count, 3);

    let mut not_count = 0;
    for pos in not_query.iter() {
        if pos.x == 2.0 {
            not_count += 1;
        }
    }
    assert_eq!(not_count, 1);
}

#[test_fork::test]
fn test_query_filter_logic() {
    let mut app = App::new();
    app.add_systems(Startup, spawn_filter_targets)
        .add_systems(Update, verify_logical_queries);

    app.set_runner(test_runner_once);
    app.run();
}

fn system_with_queued_parallel_commands(commands: Commands, par_commands: ParallelCommands) {
    commands.queue(move |_: &mut World| {
        par_commands.scope(|cmd| {
            cmd.spawn((Position { x: 100.0, y: 100.0 }, TagB));
        });
    });
}

fn verify_queued_parallel_commands(query: Query<&Position, With<TagB>>) {
    let mut found_queued = false;
    for pos in query.iter() {
        if pos.x == 100.0 && pos.y == 100.0 {
            found_queued = true;
        }
    }
    assert!(found_queued);
}

#[test_fork::test]
fn test_commands_queue_with_parallel() {
    let mut app = App::new();
    app.add_systems(Startup, system_with_queued_parallel_commands)
        .add_systems(Update, verify_queued_parallel_commands);

    app.set_runner(test_runner_once);
    app.run();
}

#[test_fork::test]
fn test_scheduling_entity_double_despawn() {
    App::new()
        .add_systems(Startup, spawn_entity)
        .add_systems(Update, double_despawn)
        .run();
}

fn spawn_entity(commands: Commands) {
    commands.spawn(TagA);
}

fn double_despawn(entity: Single<Entity, With<TagA>>, commands: Commands) {
    commands.entity(&entity).despawn().despawn();
}
