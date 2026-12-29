//! Translate editor markers into the world objects created by assignActions.
//! These are estimates: host mods, dark levels and runtime generation can
//! remove or replace a marker. An actual host snapshot always takes priority.
use super::lmp::{Map, Record};
use super::{Kind, LOCAL, Object};

impl Record {
    pub fn placement(&self, map: &Map, position: Option<(f64, f64)>) -> Option<Object> {
        let mut object = Object {
            position,
            ..Default::default()
        };
        let attrs = &self.attrs;
        let ceiling = map
            .tile(self.x.div_euclid(16) as u32, self.y.div_euclid(16) as u32)
            .is_some_and(|t| t[2] != 0);
        let ladder_z = if ceiling { -6.25 } else { -22.25 };
        // Coordinates are world units (16 per tile). The file uses tile
        // corners, the runtime uses centers plus a wall or model offset.
        let mut shift = |dx: f64, dy: f64| {
            if let Some((x, y)) = &mut object.position {
                *x += dx;
                *y += dy;
            }
        };
        let wall_offset = |side: u32, d: f64| match side {
            0 => (-d, 0.),
            1 => (0., -d),
            2 => (d, 0.),
            _ => (0., d),
        };
        // A missing model is deliberate for invisible triggers and frames
        // whose exact appearance is chosen at runtime.
        let (kind, name, sprite, z) = match self.editor {
            2 | 3 | 217 | 218 => (Kind::DoorFrame, "Door frame", 0, 0.),
            4..=7 => {
                let (dx, dy) = wall_offset(self.editor - 4, 7.);
                shift(dx, dy);
                (Kind::Torch, "Wall torch", 3, -1.)
            }
            8 if attrs[0] >= 2 => {
                let item = (attrs[0] - 2) as u64;
                let label = super::item_name(item)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Item {item}"));
                object.kind = Kind::Item;
                object.fields.insert("map_item_type".into(), item.into());
                object
                    .fields
                    .insert("name".into(), format!("{label} [map]").into());
                return Some(object);
            }
            8 => {
                // In a random slot, skill[16] is a one-based category
                // (14..16 are mixed pools), never the rolled item type.
                let category = match attrs[5] {
                    1 => "Weapon",
                    2 => "Armor",
                    3 => "Amulet",
                    4 => "Potion",
                    5 => "Scroll",
                    6 => "Magic staff",
                    7 => "Ring",
                    8 => "Spellbook",
                    9 => "Gem",
                    10 => "Thrown weapon",
                    11 => "Tool",
                    12 => "Food",
                    13 => "Book",
                    14 => "Weapon or armor",
                    15 => "Amulet or ring",
                    16 => "Scroll, staff or spellbook",
                    _ => "Random item",
                };
                object.kind = Kind::Item;
                object
                    .fields
                    .insert("map_item_category".into(), category.into());
                object
                    .fields
                    .insert("name".into(), format!("{category} [map]").into());
                return Some(object);
            }
            9 => (Kind::Gold, "Gold pile", 0, 0.),
            11 => (Kind::Exit, "Exit dungeon floor", 161, 5.5),
            12 => (Kind::Campfire, "Campfire", 162, 6.),
            14 => (Kind::Fountain, "Fountain", 163, 6.5),
            15 => (Kind::Sink, "Sink", 164, 5.),
            17 => (Kind::Lever, "Lever base", 184, 7.5),
            19 | 20 | 113 | 114 => (Kind::DoorFrame, "Gate frame", 0, 0.),
            21 => (Kind::Chest, "Chest", 188, 6.),
            32 => (Kind::Trap, "Wall arrow trap", 0, 0.),
            33 | 34 => (Kind::PressurePlate, "Pressure plate", 0, 0.),
            35 => (Kind::Vendor, "Shopkeeper", 217, 6.),
            37 => (Kind::Trap, "Minotaur trap", 0, 0.),
            38 | 102..=105 => (Kind::Trap, "Boulder trap", 0, 0.),
            39 => (
                Kind::Headstone,
                "Headstone",
                224,
                if LOCAL.theme == Some("merry") { 0. } else { 2. },
            ),
            43 => (Kind::Exit, "Ladder up", 253, ladder_z),
            44 => (Kind::Boulder, "Boulder", 245, 0.),
            45 => (Kind::Portal, "Portal", 254, 0.),
            46 => (Kind::Exit, "Secret exit", 161, 5.5),
            59 => (Kind::Furniture, "Table", 271, 8.),
            60 => (Kind::Furniture, "Chair", 272, 8.),
            61 => (Kind::Decoration, "Axe", 273, 4.),
            63 => (Kind::Portal, "Victory portal", 278, 0.),
            64 => (Kind::SpearTrap, "Spear trap", 282, 16.),
            65 | 120 => (Kind::Trap, "Magic trap", 0, 0.),
            66 => (Kind::Trap, "Wall buster", 0, 0.),
            67 => (Kind::Trap, "Wall builder", 0, 0.),
            72..=74 | 128 => (Kind::Trigger, "Teleport destination", 0, 0.),
            97 => (Kind::Trap, "Summon trap", 0, 0.),
            98..=101 => (Kind::Crystal, "Crystal shard", 587, 0.),
            106 => (Kind::Crystal, "Power crystal base", 577, 6.5),
            107 => (Kind::Trap, "Bear trap", 668, 6.75),
            108 => (Kind::Decoration, "Stalagmite column", 580, -7.75),
            109 => (Kind::Decoration, "Stalagmite", 581, 1.75),
            110 => (Kind::Decoration, "Stalagmite", 582, -1.),
            111 => (Kind::Decoration, "Stalactite", 583, -1.75),
            112 => (Kind::Decoration, "Stalactite", 584, 1.),
            115 => (Kind::TimedLever, "Timed lever base", 585, 7.5),
            116 => {
                if (0..=3).contains(&attrs[0]) {
                    object.orb_pedestal(attrs[0] as u64 + 1);
                }
                (
                    Kind::Pedestal,
                    "Orb pedestal",
                    601,
                    if attrs[3] != 0 { 15.5 } else { 4.5 },
                )
            }
            117 | 129 => (Kind::Portal, "Portal", 614, 0.),
            118 => match attrs[2] {
                0 => (Kind::Teleporter, "Teleporter up", 618, ladder_z),
                1 => (Kind::Teleporter, "Teleporter down", 619, 5.5),
                _ => (Kind::Teleporter, "Teleporter", 254, 0.),
            },
            119 => (
                Kind::Decoration,
                "Ceiling tile",
                if attrs[0] > 0 { attrs[0] } else { 621 },
                -24.,
            ),
            121 => (Kind::Furniture, "Arcane chair", 626, 8.),
            122 => (Kind::Furniture, "Arcane bed", 627, 4.),
            123 => (Kind::Furniture, "Bunk bed", 628, 1.75),
            124 => (Kind::Decoration, "Column", 629, -7.75),
            125 => (Kind::Furniture, "Podium", 630, 7.75),
            126 => (Kind::Decoration, "Piston base", 631, 0.),
            127 => {
                shift(f64::from(attrs[3]) * 0.25, f64::from(attrs[4]) * 0.25);
                (
                    Kind::Decoration,
                    "Decoration",
                    attrs[0],
                    7.5 - f64::from(attrs[2]) * 0.25,
                )
            }
            130 => {
                object.fields.insert("sound_id".into(), attrs[0].into());
                object.fields.insert("volume".into(), attrs[1].into());
                object.fields.insert(
                    "name".into(),
                    format!("Sound source {} [map]", attrs[0]).into(),
                );
                (Kind::Trigger, "Sound source", 0, 0.)
            }
            131 => {
                // Scripted lights have no visible mesh. Radius is in tiles.
                object.fields.insert("radius_tiles".into(), attrs[4].into());
                object.fields.insert("brightness".into(), attrs[1].into());
                (Kind::LightSource, "Light source", 0, 0.)
            }
            132 => (Kind::Trigger, "Text trigger", 0, 0.),
            133 => (Kind::Trigger, "Signal timer", 0, 0.),
            161 => (
                Kind::Portal,
                "Custom portal",
                attrs[0],
                7.5 - f64::from(attrs[2]) * 0.25,
            ),
            162 => {
                object.kind = Kind::Item;
                let title = self.name.as_deref().unwrap_or("Readable book");
                object
                    .fields
                    .insert("name".into(), format!("Book · {title} [map]").into());
                object.fields.insert("map_item_type".into(), 161.into());
                return Some(object);
            }
            168 | 169 => (Kind::Decoration, "Statue", 995, 3.5),
            177 => (
                Kind::Shrine,
                "Teleport shrine",
                1192,
                3.5 - f64::from(attrs[1]) * 0.25,
            ),
            178 => (
                Kind::Shrine,
                "Spell shrine",
                1193,
                3.5 - f64::from(attrs[1]) * 0.25,
            ),
            179 => {
                LOCAL.breakables.place(&mut object, attrs);
                // A zero-model, non-damageable collider only blocks movement.
                if object.sprite.is_none() && object.kind != Kind::Breakable {
                    return None;
                }
                return Some(object);
            }
            185..=187 => (Kind::Trigger, "Signal gate", 0, 0.),
            190 => (Kind::DaedalusShrine, "Daedalus shrine", 1481, -0.25),
            191 => (Kind::Bell, "Bell", 1478, 0.),
            201 => (Kind::AssistShrine, "Assist shrine", 1484, 8.),
            208..=215 => {
                let (dx, dy) = wall_offset((self.editor - 208) % 4, 7.25);
                shift(dx, dy);
                if self.editor >= 212 {
                    (Kind::Button, "Wall button", 1153, 0.)
                } else {
                    let material = [1161, 1154, 1155, 1158, 1160, 1157, 1156, 1159];
                    (
                        Kind::WallLock,
                        "Wall lock",
                        material.get(attrs[0] as usize).copied().unwrap_or(1161),
                        0.,
                    )
                }
            }
            254 => (Kind::LeafPile, "Leaf pile", 1913, 0.),
            300 => (Kind::Cauldron, "Cauldron", 1622, 7.5),
            301 => (Kind::Workbench, "Workbench", 1617, 7.5),
            302 => (Kind::Mailbox, "Mailbox", 1619, 7.5),
            303 => (Kind::Mailbox, "Mailbox", 1620, 7.5),
            // Actors have live identities. Wiring nodes have no independent
            // appearance. actLiquid removes obsolete markers 28 and 41.
            _ => return None,
        };
        object.kind = kind;
        object.sprite = u64::try_from(sprite).ok().filter(|s| *s != 0);
        object.fields.insert("z".into(), z.into());
        object
            .fields
            .entry("name")
            .or_insert_with(|| format!("{name} [map]").into());
        Some(object)
    }
}

impl Object {
    // The editor stores 0..3. assignActions converts to 1..4 and reserves
    // zero in skill[0] for an empty pedestal. The floating orb has its own UID.
    pub(super) fn orb_pedestal(&mut self, expected: u64) {
        let color = match expected {
            1 => "Blue",
            2 => "Red",
            3 => "Purple",
            4 => "Green",
            _ => return,
        };
        self.kind = Kind::Pedestal;
        self.sprite = Some(601);
        self.fields.insert("orb_type".into(), expected.into());
        self.fields.insert("orb_color".into(), color.into());
        self.fields
            .insert("name".into(), format!("{color} orb pedestal [map]").into());
    }
}
