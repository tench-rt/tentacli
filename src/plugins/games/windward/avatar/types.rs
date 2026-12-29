use serde_json::Value;

use crate::plugins::games::windward::objects::World;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub position: [f32; 3],
    pub yaw: f32,
}

impl Point {
    pub fn finite(self) -> bool {
        self.yaw.is_finite() && self.position.iter().all(|n| n.is_finite())
    }

    fn distance_squared(self, position: [f32; 3]) -> f32 {
        self.position
            .into_iter()
            .zip(position)
            .map(|(a, b)| (a - b).powi(2))
            .sum()
    }
}

fn coordinates(row: &Value) -> Option<[f32; 3]> {
    Some([
        row["x"].as_f64()? as f32,
        row["y"].as_f64().unwrap_or_default() as f32,
        row["z"].as_f64()? as f32,
    ])
}

fn dock(town: &Value) -> Option<Point> {
    // GameTown.Init rotates the dock around +Y. In Steam build 1897873,
    // the stock towns reference Dock - SP. GameDock.respawn selects the
    // highest Respawn child whose numeric name is at most the town size.
    let prefab = town["prefab"].as_str()?.strip_prefix("Towns/")?;
    if !matches!(
        prefab,
        "Nordic" | "European" | "European Town" | "Asian" | "Middle Eastern" | "Tropical"
    ) {
        return None;
    }
    let [x, y, z] = coordinates(town)?;
    let angle = town["dock_yaw"].as_f64()? as f32;
    let (right, forward, yaw) = if town["town_size"].as_i64()? >= 8 {
        (1.45, 6.45, angle)
    } else {
        (0., 7., angle - 90.)
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let point = Point {
        position: [
            x + right * cos + forward * sin,
            y,
            z - right * sin + forward * cos,
        ],
        yaw: yaw.rem_euclid(360.),
    };
    point.finite().then_some(point)
}

// A remote host runs ChooseRespawn itself. For an empty saved world we
// can verify same-faction docks and GameDock.isBlocked's five-unit range.
// Terrain pathfinding, alliances and combat cooldowns need a running game.
pub(super) fn find_dock(world: &World, team: Option<i32>) -> Option<(i32, Point)> {
    world
        .entities("Town")
        .filter_map(|town| {
            let faction = i32::try_from(town["faction_id"].as_i64()?).ok()?;
            if !(1..=7).contains(&faction) || team.is_some_and(|id| id != faction) {
                return None;
            }
            let point = dock(town)?;
            let blocked = world
                .entities("Ship")
                .filter_map(coordinates)
                .any(|position| point.distance_squared(position) < 25.);
            (!blocked).then_some((faction, point))
        })
        .min_by(|(_, a), (_, b)| {
            a.distance_squared([0.; 3])
                .total_cmp(&b.distance_squared([0.; 3]))
        })
}

pub(super) fn local_team(world: &World) -> Option<i32> {
    world
        .entities("Town")
        .filter_map(|town| i32::try_from(town["faction_id"].as_i64()?).ok())
        .filter(|id| (1..=7).contains(id))
        .min()
}
