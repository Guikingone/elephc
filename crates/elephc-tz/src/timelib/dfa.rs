//! Purpose:
//! Compiles the ordered rule table of `rules.rs` into one lazily determinized DFA, so the scanner
//! finds the winning rule of a token in a single pass over the bytes instead of re-running every
//! rule's combinator tree. Semantics are re2c's: the longest match over all rules wins and, among
//! equal ends, the earliest rule.
//!
//! Called from:
//! - `super::scan::scan` asks `longest_rule` for every token.
//! - `super::tests` cross-checks it against the combinator oracle in `re.rs`.
//!
//! Key details:
//! - The NFA is built once (`OnceLock`) and shared; the DFA states and transitions are cached per
//!   thread (`thread_local!`), so concurrent parses never contend or share mutable state.
//! - The input is virtually padded with NUL bytes, as in `re.rs`: no match may extend more than
//!   `PAD` bytes past the real input.
//! - An accept at the start position (an empty match) is never reported.

use super::re::{Re, PAD};
use super::rules::rules;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// One NFA state.
enum Node {
    /// Consumes one byte of the indexed set, then continues at `next`.
    Byte(usize, u32),
    /// Epsilon fork.
    Split(u32, u32),
    /// Accepts the rule with this table index.
    Accept(u16),
}

/// The shared NFA: nodes, the byte sets they reference and the entry state.
struct Nfa {
    nodes: Vec<Node>,
    sets: Vec<[bool; 256]>,
    start: u32,
}

/// Appends a node, returning its index.
fn add(nodes: &mut Vec<Node>, node: Node) -> u32 {
    nodes.push(node);
    (nodes.len() - 1) as u32
}

/// Interns a byte set, returning its index.
fn intern(sets: &mut Vec<[bool; 256]>, set: [bool; 256]) -> usize {
    if let Some(i) = sets.iter().position(|s| *s == set) {
        return i;
    }
    sets.push(set);
    sets.len() - 1
}

/// Compiles `re` so that matching it continues at `next`; returns the entry state.
fn compile(re: &Re, next: u32, nodes: &mut Vec<Node>, sets: &mut Vec<[bool; 256]>) -> u32 {
    match re {
        Re::Lit(l) => {
            let mut n = next;
            for &b in l.iter().rev() {
                let mut set = [false; 256];
                set[b as usize] = true;
                let si = intern(sets, set);
                n = add(nodes, Node::Byte(si, n));
            }
            n
        }
        Re::ILit(l) => {
            let mut n = next;
            for &b in l.iter().rev() {
                let mut set = [false; 256];
                set[b.to_ascii_lowercase() as usize] = true;
                set[b.to_ascii_uppercase() as usize] = true;
                let si = intern(sets, set);
                n = add(nodes, Node::Byte(si, n));
            }
            n
        }
        Re::Set(set) => {
            let si = intern(sets, **set);
            add(nodes, Node::Byte(si, next))
        }
        Re::Seq(v) => {
            let mut n = next;
            for r in v.iter().rev() {
                n = compile(r, n, nodes, sets);
            }
            n
        }
        Re::Alt(v) => {
            let entries: Vec<u32> = v.iter().map(|r| compile(r, next, nodes, sets)).collect();
            let mut it = entries.into_iter().rev();
            let mut n = it.next().expect("empty alternation");
            for e in it {
                n = add(nodes, Node::Split(e, n));
            }
            n
        }
        Re::Opt(r) => {
            let e = compile(r, next, nodes, sets);
            add(nodes, Node::Split(e, next))
        }
        Re::Star(r) => {
            let s = add(nodes, Node::Split(next, next));
            let e = compile(r, s, nodes, sets);
            nodes[s as usize] = Node::Split(e, next);
            s
        }
        Re::Plus(r) => {
            let s = add(nodes, Node::Split(next, next));
            let e = compile(r, s, nodes, sets);
            nodes[s as usize] = Node::Split(e, next);
            e
        }
        Re::Rep(r, min, max) => {
            let mut o = next;
            for _ in *min..*max {
                let e = compile(r, o, nodes, sets);
                o = add(nodes, Node::Split(e, next));
            }
            for _ in 0..*min {
                o = compile(r, o, nodes, sets);
            }
            o
        }
    }
}

/// Builds (once) the union NFA of every rule, in table order.
fn nfa() -> &'static Nfa {
    static N: OnceLock<Nfa> = OnceLock::new();
    N.get_or_init(|| {
        let mut nodes = Vec::new();
        let mut sets = Vec::new();
        let mut entries = Vec::new();
        for (idx, e) in rules().iter().enumerate() {
            let acc = add(&mut nodes, Node::Accept(idx as u16));
            entries.push(compile(&e.re, acc, &mut nodes, &mut sets));
        }
        let mut it = entries.into_iter().rev();
        let mut start = it.next().expect("empty rule table");
        for e in it {
            start = add(&mut nodes, Node::Split(e, start));
        }
        Nfa { nodes, sets, start }
    })
}

/// Marker for a transition that has not been computed yet.
const UNKNOWN: u32 = u32::MAX;
/// DFA state id of the dead (empty) state.
const DEAD: u32 = 0;

/// One determinized state.
struct State {
    /// Next-state per input byte (`UNKNOWN` until first needed).
    next: Box<[u32; 256]>,
    /// Earliest accepting rule index in this state, if any.
    accept: Option<u16>,
}

/// The per-thread lazy DFA.
struct Dfa {
    states: Vec<State>,
    /// Sorted core NFA state sets (Byte and Accept nodes only) per DFA state.
    cores: Vec<Vec<u32>>,
    index: HashMap<Vec<u32>, u32>,
    start: u32,
    /// Visited stamps of the closure walk, one per NFA node.
    seen: Vec<u32>,
    /// The stamp of the closure walk in progress.
    stamp: u32,
}

/// Adds the epsilon closure of `s` to `core`; `seen[x] == stamp` marks a visited node, so one
/// stamp per transition clears the set without touching it.
fn close(n: &Nfa, s: u32, seen: &mut [u32], stamp: u32, core: &mut Vec<u32>) {
    let mut stack = vec![s];
    while let Some(x) = stack.pop() {
        if std::mem::replace(&mut seen[x as usize], stamp) == stamp {
            continue;
        }
        match n.nodes[x as usize] {
            Node::Split(a, b) => {
                stack.push(b);
                stack.push(a);
            }
            _ => core.push(x),
        }
    }
}

impl Dfa {
    /// A DFA holding only the dead state and the start state.
    fn new() -> Self {
        let n = nfa();
        let mut d = Dfa {
            states: Vec::new(),
            cores: Vec::new(),
            index: HashMap::new(),
            start: 0,
            seen: vec![0; n.nodes.len()],
            stamp: 1,
        };
        d.intern_core(n, Vec::new());
        let mut core = Vec::new();
        close(n, n.start, &mut d.seen, 1, &mut core);
        core.sort_unstable();
        d.start = d.intern_core(n, core);
        d
    }

    /// Returns the DFA state for a sorted core set, creating it on first sight.
    fn intern_core(&mut self, n: &Nfa, core: Vec<u32>) -> u32 {
        if let Some(&id) = self.index.get(&core) {
            return id;
        }
        let accept = core
            .iter()
            .filter_map(|&x| match n.nodes[x as usize] {
                Node::Accept(r) => Some(r),
                _ => None,
            })
            .min();
        let id = self.states.len() as u32;
        self.states.push(State {
            next: Box::new([UNKNOWN; 256]),
            accept,
        });
        self.index.insert(core.clone(), id);
        self.cores.push(core);
        id
    }

    /// Computes (and caches) the transition of `state` on byte `c`.
    fn step(&mut self, state: u32, c: u8) -> u32 {
        let n = nfa();
        self.stamp += 1;
        let stamp = self.stamp;
        let mut core = Vec::new();
        for &x in &self.cores[state as usize] {
            if let Node::Byte(si, next) = n.nodes[x as usize] {
                if n.sets[si][c as usize] {
                    close(n, next, &mut self.seen, stamp, &mut core);
                }
            }
        }
        core.sort_unstable();
        let id = self.intern_core(n, core);
        self.states[state as usize].next[c as usize] = id;
        id
    }
}

thread_local! {
    /// This thread's lazily built DFA.
    static DFA: RefCell<Dfa> = RefCell::new(Dfa::new());
}

/// The longest match over all rules starting at `pos`: `(end, rule index)`, the earliest rule on
/// equal ends; `None` when no rule matches a non-empty prefix.
pub(super) fn longest_rule(inp: &[u8], pos: usize) -> Option<(usize, usize)> {
    DFA.with(|cell| {
        let mut d = cell.borrow_mut();
        let limit = inp.len() + PAD;
        let mut state = d.start;
        let mut p = pos;
        let mut best = None;
        while p < limit {
            let c = if p < inp.len() { inp[p] } else { 0 };
            let mut nx = d.states[state as usize].next[c as usize];
            if nx == UNKNOWN {
                nx = d.step(state, c);
            }
            if nx == DEAD {
                break;
            }
            state = nx;
            p += 1;
            if let Some(r) = d.states[state as usize].accept {
                best = Some((p, r as usize));
            }
        }
        best
    })
}
