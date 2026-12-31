//! The conversation as words, and the conversation made of them (M31-P12): how a program goes on when the host becomes another build of itself. Only one that is open goes over: a start or an
//! opening has a deadline that somebody waits for, and it begins anew.

use std::collections::HashMap;

use serde_json::{json, Value};

use lico_driver::InputImage;

use super::{Approval, Conn, Flight, Mapper, Phase, Waiting};
use crate::map::Opt;

impl Conn {
    pub fn said(&self) -> Option<Value> {
        (self.phase == Phase::Ready).then(|| {
            json!({
                "mapper": self.mapper.said(), "next": self.next_id, "cwd": self.cwd, "stored": self.stored, "note": self.note, "can_embed": self.can_embed, "refused": self.refused, "rests": self.rests, "settled_rest": self.settled_rest,
                "queue": self.queue.iter().map(|w| (&w.request_id, &w.text, w.joins)).collect::<Vec<_>>(),
                "flights": self.flights.iter().map(|f| (&f.id, &f.text, &f.request_id, f.observed, &f.note)).collect::<Vec<_>>(),
                "held": self.held.iter().map(|a| (&a.request_id, &a.prompt, a.options.iter().map(|o| (&o.option_id, &o.kind, &o.name)).collect::<Vec<_>>())).collect::<Vec<_>>(),
                "choosing": self.choosing, "can_see": self.can_see, "lives": self.lives.said(), "shorter": self.shorter_said(),
                "pictures": self.queue.iter().map(|w| (&w.request_id, &w.pictures)).chain(self.flights.iter().map(|f| (&f.request_id, &f.pictures))).filter(|(_, all)| !all.is_empty())
                    .map(|(id, all)| (id, all.iter().map(|p| (&p.mime, &p.data, p.size)).collect::<Vec<_>>())).collect::<Vec<_>>(),
            })
        })
    }

    pub fn of(said: &Value) -> Option<Conn> {
        let mut conn = Conn::new(said["cwd"].as_str()?.to_string(), Some(said["stored"].as_str()?.to_string()), true);
        conn.mapper = Mapper::of(&said["mapper"])?;
        conn.phase = Phase::Ready;
        conn.next_id = said["next"].as_u64()?;
        conn.note = said["note"].as_str().map(str::to_string);
        (conn.can_embed, conn.refused) = (said["can_embed"].as_bool()?, said["refused"].as_bool()?);
        conn.rests = said["rests"].as_u64()? as usize;
        let settled_rest = said["settled_rest"].as_bool().unwrap_or(false);
        conn.settled_rest = settled_rest;
        conn.swarm_rested = settled_rest;
        conn.can_see = said["can_see"].as_bool().unwrap_or(true); // a build before 0.10.94 says neither this nor a picture; agy 1.6.4 takes them
        type Kept = Vec<(String, Vec<(String, String, u64)>)>;
        let mut kept: HashMap<String, _> = serde_json::from_value::<Kept>(said["pictures"].clone()).unwrap_or_default().into_iter().collect();
        let mut pictures = |id: &str| kept.remove(id).unwrap_or_default().into_iter().map(|(mime, data, size)| InputImage { mime, data, size }).collect::<Vec<_>>();
        let queue: Vec<(String, String, bool)> = serde_json::from_value(said["queue"].clone()).ok()?;
        conn.queue = queue.into_iter().map(|(request_id, text, joins)| Waiting { pictures: pictures(&request_id), request_id, text, joins }).collect();
        let flights: Vec<(Value, String, String, bool, Option<String>)> = serde_json::from_value(said["flights"].clone()).ok()?;
        conn.flights = flights.into_iter().map(|(id, text, request_id, observed, note)| Flight { pictures: pictures(&request_id), id, text, request_id, observed, note }).collect();
        type Put = (Value, String, Vec<(String, String, String)>);
        let held: Vec<Put> = serde_json::from_value(said["held"].clone()).ok()?;
        let option = |(option_id, kind, name)| Opt { option_id, kind, name };
        conn.held = held.into_iter().map(|(request_id, prompt, options)| Approval { request_id, prompt, options: options.into_iter().map(option).collect(), tool: String::new(), command: None, cut: false }).collect();
        conn.choosing = serde_json::from_value(said["choosing"].clone()).ok()?;
        conn.lives = crate::lives::Lives::of(&said["lives"]);
        conn.shorter_of(&said["shorter"]);
        Some(conn)
    }
}
