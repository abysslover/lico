//! What a session keeps (M28-P07e): the choices a person made for it (`Settings`) and the record of it in the registry (`Entry`). Plain data, no behaviour: the session holds the
//! first and the registry holds the second, and the code that reads or writes them (`folders` for the choices, `registry` for the file) stays with those modules. A leaf: it names
//! nothing of the host but the target of a local session, so that `session` can hold its type when it becomes a component.

/// What a person chose for a session. Every field is optional; the default is "not chosen".
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Settings {
    pub cwd: Option<String>,             // a folder the person picked (canonical path; for a worktree session, `<workspace_root>/worktrees/<id>`)
    pub name: Option<String>,            // the name the person gave it; none = the default text
    pub model: Option<String>,           // `--model`; none = the program's default
    pub effort: Option<String>,          // `--effort`; none = the program's default
    pub ultracode: bool,                 // Claude's orchestration is turned on (M31-P07y)
    pub worktree_repo: Option<String>,   // canonical parent git repository when started in a worktree (M02-P06)
    pub worktree_branch: Option<String>, // branch created for that worktree (M02-P06)
    pub resume_id: Option<String>,       // provider session/thread id to resume (`M07-P03`)
    pub resume_latest: bool,             // a request, not a choice that is kept: continue the latest chat of the folder and account (`M10-P02`)
    pub without_program: bool,           // a request too (`start: false`, agy only): the session is made with its record and no program, which starts at the first input (`M25-P32`)
    pub for_another: bool,               // a request too: the session is made for one that goes on in it, and nobody is told of it before (`Session::made_for_it`)
    pub target: Option<lico_driver::Target>, // where the model of a local session is (M16-P06): a loopback endpoint, the format, the model and the window
}

/// A conversation a session went on from (M33-P34): the program that kept it, the account of Lico it was held with (none: the program's own home) and its number there. The session is where it is read and
/// gone on with; it is not a conversation beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earlier {
    pub provider: String,
    pub account: Option<String>,
    pub conversation: String,
}

/// The most of them a session remembers; the oldest is let go.
pub const MOST_EARLIER: usize = 200;

/// One context of a session (M33-P59): `contexts` says how they are counted and shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub number: u64,
    /// The program, and the account of Lico (none: the program's own home). Of the one that goes on they are the session's.
    pub provider: String,
    pub account: Option<String>,
    /// None while the program has not named it, and where nothing tells it surely. Two contexts can have one: a program that makes its conversation shorter goes on in it.
    pub conversation: Option<String>,
    /// Unix seconds; 0 when it is not known.
    pub began: u64,
    /// None while it goes on.
    pub ended: Option<u64>,
    /// The models that answered in it, as the program reported them.
    pub models: Vec<String>,
}

/// What the registry file holds of one session (`registry::load` reads it, `registry::save` writes it, `Session::recovered` takes its place from it).
pub struct Entry {
    pub session: String,
    pub provider: String,
    pub generation: u64,
    pub account: Option<String>,
    pub credential_generation: u64,
    pub provider_session: Option<String>,
    pub state_at: u64,
    pub last_active_at: u64,
    pub auto_title: Option<String>,
    pub mode: &'static str,
    pub account_removed: bool, // the account it was bound to was removed with its sessions detached
    pub settings: Settings,
    pub tokens: Option<(u64, u64)>,
    pub tab_closed: bool,
    pub waiting: Vec<(String, String)>, // what waited for the program when the host ended: request id and text
    pub keeps_waiting: bool, // a change of the program left it for the next start, whoever asks for that (`Session::keeps_waiting`)
    pub made_by: Option<String>, // the session whose agent asked for this one
    pub earlier: Vec<Earlier>, // the conversations it went on from, the oldest first
    pub contexts: Vec<Context>, // its contexts, the oldest first (M33-P59); none: not counted yet
    pub hops: (u32, u64), // how many sessions in a row forwarded the text it works on, and when that was said
}
