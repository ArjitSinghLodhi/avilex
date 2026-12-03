use crate::{
    app_impl::APP_BUILT,
    world::{ENTITIES_SPAWNED, archetypes::ComponentColumn},
};
use indexmap::IndexMap;
use parking_lot::{Mutex, RwLockReadGuard};
use rustc_hash::FxBuildHasher;
use std::any::{Any, TypeId};

pub(crate) mod added;
pub(crate) mod changed;
pub(crate) mod removed;

pub(crate) fn verify_app_not_built_yet<'a>(
    context: &str,
) -> (RwLockReadGuard<'a, bool>, RwLockReadGuard<'a, bool>) {
    macro_rules! violation {
        ($reason:expr) => {
            panic!(
                "AvilexLazyReactivityViolation\n\
                 -> Reason: {}\n\
                 -> Cause: Tracked component pipelines must be registered before the app is built or entities are spawned.\n\
                 -> Context: {}\n",
                $reason, context
            )
        };
    }

    let built = APP_BUILT.read();
    if *built {
        violation!("App has already been built.");
    }

    let entities_spawned_lock = ENTITIES_SPAWNED.read();
    if *entities_spawned_lock {
        violation!("Entities have already been spawned.");
    }

    (built, entities_spawned_lock)
}

pub(crate) struct TrackedComponentMeta {
    pub(crate) marker_id: TypeId,
    pub(crate) create_marker_column: fn() -> ComponentColumn,
    pub(crate) push_default_marker: fn(&ComponentColumn),
    pub(crate) clear_column_states: fn(&mut dyn Any),
}

pub(crate) static TRACKED_COMPONENTS: Mutex<
    IndexMap<TypeId, Vec<TrackedComponentMeta>, FxBuildHasher>,
> = Mutex::new(IndexMap::with_hasher(FxBuildHasher));
