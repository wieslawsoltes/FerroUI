//! Shared selection rules for scene queries, independent of simulation contacts.

use crate::body::{BodyHandle, BodyType, RigidBody};
use crate::material::CollisionFilter;

/// Reusable, allocation-free selection for rays, overlaps, casts and point queries.
///
/// Layer/group rules are bilateral, exactly as for simulation collisions. Exclusions
/// compare complete generational handles, so removing an excluded body does not hide
/// a different body that later reuses its slot. The borrowed exclusion list can be
/// retained by the caller, for example for an articulated character or editor selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryFilter<'a> {
    pub collision_filter: CollisionFilter,
    pub exclude_body: Option<BodyHandle>,
    pub exclude_bodies: &'a [BodyHandle],
    pub include_static: bool,
    pub include_kinematic: bool,
    pub include_dynamic: bool,
    pub include_sensors: bool,
    pub include_solids: bool,
}

impl<'a> QueryFilter<'a> {
    pub const ALL: Self = Self {
        collision_filter: CollisionFilter::ALL,
        exclude_body: None,
        exclude_bodies: &[],
        include_static: true,
        include_kinematic: true,
        include_dynamic: true,
        include_sensors: true,
        include_solids: true,
    };

    /// Solid bodies of every motion type; suitable for movement and visibility casts.
    pub const SOLIDS: Self = Self {
        include_sensors: false,
        ..Self::ALL
    };

    pub const fn with_collision_filter(mut self, filter: CollisionFilter) -> Self {
        self.collision_filter = filter;
        self
    }

    pub const fn excluding(mut self, body: BodyHandle) -> Self {
        self.exclude_body = Some(body);
        self
    }

    pub const fn excluding_bodies(mut self, bodies: &'a [BodyHandle]) -> Self {
        self.exclude_bodies = bodies;
        self
    }

    pub const fn dynamic_only(mut self) -> Self {
        self.include_static = false;
        self.include_kinematic = false;
        self.include_dynamic = true;
        self
    }

    pub const fn sensors_only(mut self) -> Self {
        self.include_sensors = true;
        self.include_solids = false;
        self
    }

    #[inline]
    pub fn matches(self, body: &RigidBody) -> bool {
        let motion_matches = match body.body_type {
            BodyType::Static => self.include_static,
            BodyType::Kinematic => self.include_kinematic,
            BodyType::Dynamic => self.include_dynamic,
        };
        motion_matches
            && if body.is_sensor {
                self.include_sensors
            } else {
                self.include_solids
            }
            && Some(body.handle) != self.exclude_body
            && !self.exclude_bodies.contains(&body.handle)
            && self.collision_filter.should_collide(body.filter)
    }
}

impl Default for QueryFilter<'_> {
    fn default() -> Self {
        Self::ALL
    }
}

impl From<CollisionFilter> for QueryFilter<'_> {
    fn from(filter: CollisionFilter) -> Self {
        Self::ALL.with_collision_filter(filter)
    }
}
