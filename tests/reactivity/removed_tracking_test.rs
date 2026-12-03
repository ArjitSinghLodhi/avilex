use avilex::prelude::*;

#[derive(PartialEq, Component)]
enum EntityTag {
    RemovalTarget,
    DespawnTarget,
    UntouchedNeighbor,
}

#[derive(Component)]
#[allow(dead_code)]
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

#[derive(Resource)]
struct FrameCounter {
    current_frame: u32,
}

fn increment_frame_system(mut counter: ResMut<FrameCounter>) {
    counter.current_frame += 1;
}

fn setup_removal_entities(commands: Commands) {
    commands.spawn((
        Position { x: 1.0, y: 1.0 },
        Velocity { x: 5.0, y: 5.0 },
        EntityTag::RemovalTarget,
    ));
    commands.spawn((
        Position { x: 1.5, y: 1.5 },
        Velocity { x: 2.0, y: 2.0 },
        EntityTag::DespawnTarget,
    ));
    commands.spawn((Position { x: 2.0, y: 2.0 }, EntityTag::UntouchedNeighbor));
}

fn apply_frame_1_mutations(query: Query<(Entity, &EntityTag)>, commands: Commands) {
    for (entity, tag) in query.iter() {
        let entity_cmd = commands.entity(entity);
        match tag {
            EntityTag::RemovalTarget => {
                entity_cmd.remove::<Velocity>();
            }
            EntityTag::DespawnTarget => {
                entity_cmd.remove::<Velocity>();
                entity_cmd.despawn();
            }
            EntityTag::UntouchedNeighbor => {}
        }
    }
}

fn verify_frame_1_removal_isolation(removed_vel: RemovedComponents<Velocity>) {
    let mut removal_visible_early = false;
    for _entity in removed_vel.iter() {
        removal_visible_early = true;
    }
    assert!(
        !removal_visible_early,
        "Double buffer leak! RemovedComponents<Velocity> visible on write frame."
    );
}

fn verify_frame_2_removal_reads(
    removed_vel: RemovedComponents<Velocity>,
    query_neighbor: Query<&EntityTag, (With<Position>, Without<Velocity>)>,
) {
    let mut tracking_count = 0;
    for _entity in removed_vel.iter() {
        tracking_count += 1;
    }

    assert_eq!(
        tracking_count, 1,
        "Engine failure! Expected exactly 1 entity removal handle, found {}.",
        tracking_count
    );

    let mut neighbor_intact = false;
    for tag in query_neighbor.iter() {
        if *tag == EntityTag::UntouchedNeighbor {
            neighbor_intact = true;
        }
    }
    assert!(
        neighbor_intact,
        "Archetype neighbor layout was corrupted during buffered component removals."
    );
}

fn verify_frame_3_removal_decay(removed_vel: RemovedComponents<Velocity>) {
    let mut removal_active = false;
    for _entity in removed_vel.iter() {
        removal_active = true;
    }
    assert!(
        !removal_active,
        "RemovedComponents<Velocity> failed to naturally decay after its visibility frame."
    );
}

#[test_fork::test]
fn test_double_buffered_removals() {
    let mut app = App::new();
    app.insert_resource(FrameCounter { current_frame: 0 })
        .add_systems(Startup, setup_removal_entities)
        .add_systems(
            Update,
            (
                increment_frame_system,
                apply_frame_1_mutations.run_if(
                    |counter: ParallelResourceAccessor<FrameCounter>| {
                        counter.scope(|c| c.current_frame == 1)
                    },
                ),
                verify_frame_1_removal_isolation.run_if(
                    |counter: ParallelResourceAccessor<FrameCounter>| {
                        counter.scope(|c| c.current_frame == 1)
                    },
                ),
                verify_frame_2_removal_reads.run_if(
                    |counter: ParallelResourceAccessor<FrameCounter>| {
                        counter.scope(|c| c.current_frame == 2)
                    },
                ),
                verify_frame_3_removal_decay.run_if(
                    |counter: ParallelResourceAccessor<FrameCounter>| {
                        counter.scope(|c| c.current_frame == 3)
                    },
                ),
            )
                .chain(),
        );

    app.set_runner(test_runner_removals);
    app.run();
}

fn test_runner_removals(app: &mut App) {
    app.build();
    app.run_startup();
    app.update();
    app.update();
    app.update();
}

#[test_fork::test]
#[should_panic(expected = "AvilexLazyReactivityViolation")]
fn test_register_trackers_after_app_built_panic() {
    let mut app = App::new();
    app.build();
    app.register_removal_trackers::<Position>();
}

#[test_fork::test]
#[should_panic(expected = "AvilexLazyReactivityViolation")]
fn test_register_trackers_after_entity_spawned_panic() {
    let mut app = App::new();
    app.world_mut().spawn(Position { x: 10.0, y: 10.0 });
    app.register_removal_trackers::<Position>();
}
