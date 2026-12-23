use super::GameSession;
use crate::model::{EntityView, Game, Gravity, Phase};
use ferroui_base::media::{ITransform, MatrixTransform};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{Matrix, Ref, RelativePoint, Visual, WeakRef};
use ferroui_controls::Control;
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(super) const SCALE: f64 = 52.0;

#[derive(Clone, PartialEq)]
pub(super) struct Hud {
    pub room: usize,
    pub room_title: String,
    pub subtitle: &'static str,
    pub hint: &'static str,
    pub phase: Phase,
    pub aim: f64,
    pub power: f64,
    pub gravity: Gravity,
    pub delivered: u32,
    pub goal: u32,
    pub remaining: u32,
    pub launch_ready: bool,
    pub active: usize,
    pub pulses: u32,
    pub score: u32,
    pub stars: u8,
    pub unlocked: usize,
    pub completed: Vec<bool>,
    pub fields: Vec<bool>,
    pub message: String,
    pub best: String,
    pub telemetry: String,
    pub frames: u64,
    pub clock: bool,
}

impl Hud {
    fn read(game: &Game, frames: u64, clock: bool) -> Self {
        let stats = game.telemetry();
        let record = &game.records()[game.level_index()];
        Self {
            room: game.level_index(),
            room_title: format!("{:02}  {}", game.level_index() + 1, game.level().name),
            subtitle: game.level().subtitle,
            hint: game.level().hint,
            phase: game.phase(),
            aim: game.aim() as f64,
            power: game.power() as f64,
            gravity: game.gravity(),
            delivered: game.delivered(),
            goal: game.goal(),
            remaining: game.launches_remaining(),
            launch_ready: game.can_launch(),
            active: game.active_capsules(),
            pulses: game.pulses_remaining(),
            score: game.score(),
            stars: game.stars(),
            unlocked: game.highest_unlocked(),
            completed: game.records().iter().map(|record| record.completed).collect(),
            fields: game.fields().iter().map(|field| field.enabled).collect(),
            message: game.message().to_owned(),
            best: if record.completed {
                format!("Best {} pts · {}/3 stars", record.best_score, record.stars)
            } else {
                "Find a clean route".to_owned()
            },
            telemetry: format!(
                "{} bodies · {} active · {} contacts · {} joints · {} CCD events\nPhysics {:.2} ms · elapsed {:.1} s · fixed step 120 Hz",
                stats.total_bodies, stats.active_bodies, stats.contact_manifolds,
                stats.active_joints, stats.ccd_events, stats.total_us as f64 / 1000.0,
                game.elapsed(),
            ),
            frames,
            clock,
        }
    }

    pub fn can_launch(&self) -> bool {
        self.launch_ready
    }

    pub fn can_edit(&self) -> bool {
        !matches!(self.phase, Phase::Won | Phase::Lost)
    }

    pub fn phase_label(&self) -> &'static str {
        match self.phase {
            Phase::Ready => "Ready to launch",
            Phase::Running => "Relay in motion",
            Phase::Paused => "Paused",
            Phase::Won => "Relay complete",
            Phase::Lost => "Try a new route",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Command {
    Launch,
    Pause,
    Retry,
    Next,
    Level(usize),
    Field(usize),
    Gravity(Gravity),
    Pulse,
    Aim(f32),
    Power(f32),
}

struct Binding {
    id: u32,
    target: WeakRef<Control>,
    transform: Ref<MatrixTransform>,
    last: Matrix,
    visible: bool,
}

pub(super) struct Controller {
    pub session: GameSession,
    pub hud: Signal<Hud>,
    pub revision: Signal<u64>,
    timer: Rc<DispatcherTimer>,
    tick_subscription: RefCell<Option<Subscription>>,
    mounted: Cell<bool>,
    disposed: Cell<bool>,
    previous: Cell<Instant>,
    bindings: RefCell<Vec<Binding>>,
    poses: RefCell<Vec<EntityView>>,
}

impl Controller {
    pub fn new(session: GameSession) -> Rc<Self> {
        let hud = signal(Hud::read(&session.game.borrow(), 0, false));
        let timer = DispatcherTimer::new();
        timer.set_interval(Duration::from_secs_f64(1.0 / 60.0));
        let controller = Rc::new(Self {
            session,
            hud,
            revision: signal(0),
            timer,
            tick_subscription: RefCell::new(None),
            mounted: Cell::new(false),
            disposed: Cell::new(false),
            previous: Cell::new(Instant::now()),
            bindings: RefCell::new(Vec::with_capacity(40)),
            poses: RefCell::new(Vec::with_capacity(40)),
        });
        let weak = Rc::downgrade(&controller);
        *controller.tick_subscription.borrow_mut() = Some(controller.timer.tick(move |timer| {
            if let Some(controller) = weak.upgrade() {
                controller.tick();
            } else {
                timer.stop();
            }
        }));
        controller
    }

    pub fn command(&self, command: Command) {
        if self.disposed.get() || !self.hud.is_alive() {
            return;
        }
        let mut rebuild = false;
        {
            let mut game = self.session.game.borrow_mut();
            match command {
                Command::Launch => {
                    game.launch();
                }
                Command::Pause => game.toggle_pause(),
                Command::Retry => {
                    game.restart();
                    rebuild = true;
                }
                Command::Next => rebuild = game.next_level(),
                Command::Level(level) => {
                    if level != game.level_index() {
                        rebuild = game.load_level(level);
                    }
                }
                Command::Field(field) => {
                    game.toggle_field(field);
                }
                Command::Gravity(gravity) => game.set_gravity(gravity),
                Command::Pulse => {
                    game.pulse();
                }
                Command::Aim(angle) => game.set_aim(angle),
                Command::Power(power) => game.set_power(power),
            }
        }
        self.sync_clock();
        self.publish();
        if rebuild {
            self.revision.update(|value| *value += 1);
        } else {
            self.sync_visuals();
        }
    }

    pub fn set_mounted(&self, mounted: bool) {
        if self.disposed.get() {
            return;
        }
        self.mounted.set(mounted);
        self.sync_clock();
        self.publish();
    }

    pub fn dispose(&self) {
        self.disposed.set(true);
        self.mounted.set(false);
        self.timer.stop();
        self.tick_subscription.borrow_mut().take();
        self.session.clock_running.set(false);
        self.bindings.borrow_mut().clear();
    }

    pub fn clear_bindings(&self) {
        self.bindings.borrow_mut().clear();
    }

    pub fn bind(&self, entity: EntityView, target: Ref<Control>) {
        let matrix = entity_matrix(&entity);
        let transform = MatrixTransform::with_matrix(matrix);
        let value: Rc<dyn ITransform> = (&transform).into();
        target.set_current_value(
            Visual::render_transform_origin_property(),
            RelativePoint::TOP_LEFT,
        );
        target.set_current_value(Visual::render_transform_property(), Some(value));
        target.set_is_visible(entity.active);
        self.bindings.borrow_mut().push(Binding {
            id: entity.id,
            target: target.downgrade(),
            transform,
            last: matrix,
            visible: entity.active,
        });
    }

    fn sync_clock(&self) {
        let active = self.mounted.get()
            && !self.disposed.get()
            && self.hud.is_alive()
            && self.session.game.borrow().phase() == Phase::Running;
        if active {
            if !self.session.clock_running.replace(true) {
                self.previous.set(Instant::now());
                self.timer.start();
            }
        } else {
            self.timer.stop();
            self.session.clock_running.set(false);
        }
    }

    fn tick(&self) {
        if !self.mounted.get()
            || self.disposed.get()
            || !self.hud.is_alive()
            || self.session.game.borrow().phase() != Phase::Running
        {
            self.timer.stop();
            self.session.clock_running.set(false);
            return;
        }
        let elapsed = self
            .previous
            .replace(Instant::now())
            .elapsed()
            .as_secs_f32()
            .min(0.1);
        self.session.game.borrow_mut().advance(elapsed);
        self.session.ticks.set(self.session.ticks.get() + 1);
        self.sync_visuals();
        self.sync_clock();
        // Geometry is updated at frame rate; text, statistics, and other layout-bearing
        // properties are only sampled at 10 Hz unless a gameplay transition needs them.
        let changed = {
            let game = self.session.game.borrow();
            self.hud.with_untracked(|hud| {
                hud.phase != game.phase()
                    || hud.delivered != game.delivered()
                    || hud.active != game.active_capsules()
                    || hud.launch_ready != game.can_launch()
            })
        };
        if changed || self.session.ticks.get() % 6 == 0 {
            self.publish();
        }
    }

    fn publish(&self) {
        if self.hud.is_alive() {
            let value = Hud::read(
                &self.session.game.borrow(),
                self.session.ticks.get(),
                self.session.clock_running.get(),
            );
            // Publish after the model borrow ends: binding callbacks are synchronous.
            self.hud.set_if_changed(value);
        }
    }

    fn sync_visuals(&self) {
        let mut poses = self.poses.borrow_mut();
        poses.clear();
        poses.extend_from_slice(self.session.game.borrow().entities());
        self.bindings.borrow_mut().retain_mut(|binding| {
            let Some(target) = binding.target.upgrade() else {
                return false;
            };
            let Some(entity) = poses.iter().find(|entity| entity.id == binding.id) else {
                target.set_is_visible(false);
                return false;
            };
            if binding.visible != entity.active {
                target.set_is_visible(entity.active);
                binding.visible = entity.active;
            }
            if entity.active {
                let matrix = entity_matrix(entity);
                if binding.last != matrix {
                    binding.transform.set_matrix(matrix);
                    binding.last = matrix;
                }
            }
            true
        });
    }
}

fn entity_matrix(entity: &EntityView) -> Matrix {
    let (sin, cos) = (entity.angle as f64).sin_cos();
    let half_x = entity.size.x as f64 * SCALE * 0.5;
    let half_y = entity.size.y as f64 * SCALE * 0.5;
    Matrix::new(
        cos,
        sin,
        -sin,
        cos,
        entity.position.x as f64 * SCALE - half_x * cos + half_y * sin,
        entity.position.y as f64 * SCALE - half_x * sin - half_y * cos,
    )
}
