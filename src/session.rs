use crate::model::{OUTPUT_FPS, TimelapseSpeed};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const MANIFEST_NAME: &str = "session.json";

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Recording,
    Rendering,
    Complete,
    RenderFailed,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SessionManifest {
    pub version: u32,
    pub started_at: DateTime<Local>,
    pub completed_at: Option<DateTime<Local>>,
    pub speed_multiplier: u32,
    pub capture_interval_seconds: f64,
    pub output_fps: u32,
    pub width: u32,
    pub height: u32,
    pub captured_frames: u64,
    pub status: SessionStatus,
    pub output_file: Option<String>,
}

#[derive(Debug)]
pub struct Session {
    root: PathBuf,
    manifest: SessionManifest,
}

impl Session {
    pub fn create(base: &Path, speed: TimelapseSpeed) -> Result<Self> {
        let started_at = Local::now();
        let name = started_at.format("%Y-%m-%d_%H-%M-%S-%3f").to_string();
        let root = base.join(name);
        fs::create_dir_all(root.join("frames"))
            .with_context(|| format!("could not create {}", root.display()))?;

        let session = Self {
            root,
            manifest: SessionManifest {
                version: 1,
                started_at,
                completed_at: None,
                speed_multiplier: speed.multiplier(),
                capture_interval_seconds: speed.frame_interval().as_secs_f64(),
                output_fps: OUTPUT_FPS,
                width: 1920,
                height: 1080,
                captured_frames: 0,
                status: SessionStatus::Recording,
                output_file: None,
            },
        };
        session.persist_manifest()?;
        Ok(session)
    }

    pub fn save_frame(&mut self, jpeg: &[u8]) -> Result<u64> {
        if jpeg.is_empty() {
            bail!("camera produced an empty frame");
        }

        let index = self.manifest.captured_frames + 1;
        let final_path = self.frames_dir().join(format!("frame-{index:08}.jpg"));
        let temporary_path = final_path.with_extension("jpg.part");
        fs::write(&temporary_path, jpeg)
            .with_context(|| format!("could not write {}", temporary_path.display()))?;
        fs::rename(&temporary_path, &final_path)
            .with_context(|| format!("could not finalize {}", final_path.display()))?;

        self.manifest.captured_frames = index;
        self.persist_manifest()?;
        Ok(index)
    }

    pub fn recover_latest(base: &Path) -> Result<Option<Self>> {
        if !base.exists() {
            return Ok(None);
        }

        let mut sessions = Vec::new();
        for entry in
            fs::read_dir(base).with_context(|| format!("could not inspect {}", base.display()))?
        {
            let Ok(entry) = entry else {
                continue;
            };
            let root = entry.path();
            if !root.is_dir() {
                continue;
            }
            let Ok(contents) = fs::read(root.join(MANIFEST_NAME)) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_slice::<SessionManifest>(&contents) else {
                continue;
            };
            if manifest.captured_frames > 0 && !matches!(manifest.status, SessionStatus::Complete) {
                sessions.push(Self { root, manifest });
            }
        }
        sessions.sort_by_key(|session| session.manifest.started_at);
        Ok(sessions.pop())
    }

    pub fn begin_render(&mut self) -> Result<()> {
        self.manifest.status = SessionStatus::Rendering;
        self.persist_manifest()
    }

    pub fn complete_render(&mut self) -> Result<()> {
        self.manifest.status = SessionStatus::Complete;
        self.manifest.completed_at = Some(Local::now());
        self.manifest.output_file = Some("timelapse.mp4".to_owned());
        self.persist_manifest()
    }

    pub fn fail_render(&mut self) -> Result<()> {
        self.manifest.status = SessionStatus::RenderFailed;
        self.persist_manifest()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn frames_dir(&self) -> PathBuf {
        self.root.join("frames")
    }

    pub fn frame_count(&self) -> u64 {
        self.manifest.captured_frames
    }

    fn persist_manifest(&self) -> Result<()> {
        let final_path = self.root.join(MANIFEST_NAME);
        let temporary_path = self.root.join(format!("{MANIFEST_NAME}.part"));
        let contents = serde_json::to_vec_pretty(&self.manifest)?;
        fs::write(&temporary_path, contents)
            .with_context(|| format!("could not write {}", temporary_path.display()))?;
        fs::rename(&temporary_path, &final_path)
            .with_context(|| format!("could not finalize {}", final_path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_frames_and_manifest_are_durable() {
        let temp = tempfile::tempdir().unwrap();
        let mut session = Session::create(temp.path(), TimelapseSpeed::Recommended120x).unwrap();

        assert_eq!(session.save_frame(b"jpeg-data").unwrap(), 1);
        assert_eq!(
            fs::read(session.frames_dir().join("frame-00000001.jpg")).unwrap(),
            b"jpeg-data"
        );

        let manifest: SessionManifest =
            serde_json::from_slice(&fs::read(session.root().join(MANIFEST_NAME)).unwrap()).unwrap();
        assert_eq!(manifest.captured_frames, 1);
        assert_eq!(manifest.speed_multiplier, 120);
        assert!(!session.root().join("session.json.part").exists());

        let recovered = Session::recover_latest(temp.path()).unwrap().unwrap();
        assert_eq!(recovered.frame_count(), 1);
        assert_eq!(recovered.root(), session.root());
    }
}
