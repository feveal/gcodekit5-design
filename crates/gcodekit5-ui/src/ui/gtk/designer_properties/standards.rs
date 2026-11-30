use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Deserialize, Default)]
pub struct MechanicalStandards {
    pub gears: GearStandards,
    pub sprockets: Vec<SprocketStandard>,
    pub timing_pulleys: Vec<PulleyStandard>,
}

#[derive(Debug, Deserialize, Default)]
pub struct GearStandards {
    pub modules: Vec<f64>,
    pub pressure_angles: Vec<f64>,
}

#[derive(Debug, Deserialize)]
pub struct SprocketStandard {
    pub id: String,
    pub name: String,
    pub pitch: f64,
    pub roller_diameter: f64,
}

#[derive(Debug, Deserialize)]
pub struct PulleyStandard {
    pub id: String,
    pub name: String,
    pub pitch: f64,
}

fn load_standards() -> &'static Result<MechanicalStandards, String> {
    static STANDARDS: OnceLock<Result<MechanicalStandards, String>> = OnceLock::new();
    STANDARDS.get_or_init(|| {
        let json_data = include_str!("standards.json");
        serde_json::from_str(json_data).map_err(|err| {
            let msg = format!("Error en standards.json: {}", err);
            tracing::error!("{}", msg);
            msg
        })
    })
}

pub fn get_standards() -> &'static MechanicalStandards {
    static EMPTY: MechanicalStandards = MechanicalStandards {
        gears: GearStandards {
            modules: Vec::new(),
            pressure_angles: Vec::new(),
        },
        sprockets: Vec::new(),
        timing_pulleys: Vec::new(),
    };

    match load_standards() {
        Ok(stds) => stds,
        Err(_) => &EMPTY,
    }
}

/// Devuelve `Some(mensaje_de_error)` si `standards.json` está mal formado.
pub fn standards_load_error() -> Option<&'static str> {
    load_standards().as_ref().err().map(|s| s.as_str())
}
