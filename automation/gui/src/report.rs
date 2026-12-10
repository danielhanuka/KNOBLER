//! Machine-readable run report. The Hebrew `message` is one line for the owner.

use crate::disk;
use crate::text;
use crate::{Error, Result};
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Completed,
    Stopped,
    Suspended,
    Denied,
    Asked,
    Failed,
}

impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Completed => "completed",
            RunStatus::Stopped => "stopped",
            RunStatus::Suspended => "suspended",
            RunStatus::Denied => "denied",
            RunStatus::Asked => "asked",
            RunStatus::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<RunStatus> {
        Some(match value {
            "completed" => RunStatus::Completed,
            "stopped" => RunStatus::Stopped,
            "suspended" => RunStatus::Suspended,
            "denied" => RunStatus::Denied,
            "asked" => RunStatus::Asked,
            "failed" => RunStatus::Failed,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    pub status: RunStatus,
    pub steps_completed: usize,
    pub code: String,
    pub message: String,
    pub reads: Vec<(String, String)>,
    pub spawned_pids: Vec<u32>,
    pub surviving_pids: Vec<u32>,
    pub worker_pid: Option<u32>,
}

impl RunReport {
    pub fn stopped_idle() -> RunReport {
        RunReport {
            status: RunStatus::Stopped,
            steps_completed: 0,
            code: "stopped".into(),
            message: text::stopped_idle(),
            reads: Vec::new(),
            spawned_pids: Vec::new(),
            surviving_pids: Vec::new(),
            worker_pid: None,
        }
    }

    pub fn suspended_idle() -> RunReport {
        RunReport {
            status: RunStatus::Suspended,
            steps_completed: 0,
            code: "screen_locked".into(),
            message: text::suspended_idle(),
            reads: Vec::new(),
            spawned_pids: Vec::new(),
            surviving_pids: Vec::new(),
            worker_pid: None,
        }
    }

    pub fn render(&self) -> String {
        format!(
            "status={}\nsteps={}\ncode={}\nsurviving={}\npids={}\nreads={}\nmessage={}\n",
            self.status.as_str(),
            self.steps_completed,
            self.code,
            self.surviving_pids.len(),
            join_pids(&self.spawned_pids),
            join_reads(&self.reads),
            one_line(&self.message)
        )
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        disk::write_atomic(path, self.render().as_bytes())?;
        Ok(())
    }

    pub fn read(path: &Path) -> Result<RunReport> {
        let text = fs::read_to_string(path)?;
        parse_render(&text)
            .ok_or_else(|| Error::Protocol(format!("bad result file {}", path.display())))
    }
}

fn one_line(message: &str) -> String {
    message.replace(['\n', '\r'], " ")
}

fn join_pids(pids: &[u32]) -> String {
    pids.iter()
        .map(|pid| pid.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn join_reads(reads: &[(String, String)]) -> String {
    reads
        .iter()
        .map(|(id, value)| format!("{id}={value}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_render(text: &str) -> Option<RunReport> {
    let mut status = None;
    let mut steps = None;
    let mut code = None;
    let mut message = None;
    let mut reads = String::new();
    let mut pids = String::new();
    let mut surviving = 0usize;
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "status" => status = RunStatus::parse(value),
            "steps" => steps = value.parse().ok(),
            "code" => code = Some(value.to_string()),
            "surviving" => surviving = value.parse().ok()?,
            "pids" => pids = value.to_string(),
            "reads" => reads = value.to_string(),
            "message" => message = Some(value.to_string()),
            _ => return None,
        }
    }
    let spawned_pids = parse_pids(&pids);
    Some(RunReport {
        status: status?,
        steps_completed: steps?,
        code: code?,
        message: message?,
        reads: parse_reads(&reads),
        spawned_pids: spawned_pids.clone(),
        surviving_pids: if surviving == 0 {
            Vec::new()
        } else {
            spawned_pids
        },
        worker_pid: None,
    })
}

fn parse_pids(text: &str) -> Vec<u32> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(',')
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn parse_reads(text: &str) -> Vec<(String, String)> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(',')
        .filter_map(|part| {
            let (id, value) = part.split_once('=')?;
            Some((id.to_string(), value.to_string()))
        })
        .collect()
}
