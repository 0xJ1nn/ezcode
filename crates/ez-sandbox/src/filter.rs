//! What a fenced command may not ask the kernel for on Linux: the ways around the mounts and the network of the
//! sandbox. A program for the kernel's own small machine, which looks at the number of each call.

/// One step, laid out as the kernel's `sock_filter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    code: u16,
    yes: u8,
    no: u8,
    value: u32,
}

const LOAD: u16 = 0x20;
const IS_EQUAL: u16 = 0x15;
const IS_AT_LEAST: u16 = 0x35;
const HAS_BIT: u16 = 0x45;
const ANSWER: u16 = 0x06;

/// Where the number of the call, the kind of processor and the first two arguments stand.
const CALL: u32 = 0;
const PROCESSOR: u32 = 4;
const FIRST: u32 = 16;
const SECOND: u32 = 24;

const ALLOW: u32 = 0x7fff_0000;
/// "Operation not permitted".
const REFUSE: u32 = 0x0005_0000 | 1;
/// "Function not implemented", after which the C library uses the older call.
const MISSING: u32 = 0x0005_0000 | 38;

/// The numbers of calls that differ between processors.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Calls {
    processor: u32,
    /// Numbers from here on belong to another way of calling, with other rules.
    others_from: Option<u32>,
    socket: u32,
    ioctl: u32,
    clone: u32,
    unshare: u32,
    /// Mounting, entering namespaces, and the kernel's store of keys.
    closed: [u32; 7],
}

#[cfg(any(target_arch = "x86_64", test))]
pub(crate) const X86_64: Calls = Calls {
    processor: 0xc000_003e,
    others_from: Some(0x4000_0000),
    socket: 41,
    ioctl: 16,
    clone: 56,
    unshare: 272,
    // mount, umount2, pivot_root, setns, add_key, request_key, keyctl
    closed: [165, 166, 155, 308, 248, 249, 250],
};

#[cfg(any(target_arch = "aarch64", test))]
pub(crate) const AARCH64: Calls = Calls {
    processor: 0xc000_00b7,
    others_from: None,
    socket: 198,
    ioctl: 29,
    clone: 220,
    unshare: 97,
    closed: [40, 39, 41, 268, 217, 218, 219],
};

/// Newer calls have one number everywhere: `io_uring`, which opens sockets past this filter, and mounting, from
/// `open_tree` to `fspick`, `mount_setattr` and `open_tree_attr`.
const CLOSED: [u32; 11] = [425, 426, 427, 428, 429, 430, 431, 432, 433, 442, 467];
const CLONE3: u32 = 435;
/// A new namespace for users or for mounts, in which the mounts of the sandbox could be moved away.
const NEW_NAMESPACE: u32 = 0x1000_0000 | 0x0002_0000;
/// The network of the sandbox, version 4 and 6, and asking which addresses it has. Sockets that are files would
/// lead to programs outside, such as Docker, and the others past the sandbox's own network.
const FAMILIES: [u32; 3] = [2, 10, 16];
/// Typing into the terminal the command was started from.
const TYPING: [u32; 2] = [0x5412, 0x541c];

/// The filter for a processor.
pub(crate) fn steps(calls: &Calls) -> Vec<Step> {
    let mut steps = vec![
        load(PROCESSOR),
        test(IS_EQUAL, calls.processor, 1, 0),
        answer(REFUSE),
        load(CALL),
    ];
    if let Some(from) = calls.others_from {
        steps.extend([test(IS_AT_LEAST, from, 0, 1), answer(REFUSE)]);
    }
    steps.extend([test(IS_EQUAL, CLONE3, 0, 1), answer(MISSING)]);
    for call in calls.closed.iter().chain(&CLOSED) {
        steps.extend([test(IS_EQUAL, *call, 0, 1), answer(REFUSE)]);
    }
    for call in [calls.clone, calls.unshare] {
        steps.extend([
            test(IS_EQUAL, call, 0, 4),
            load(FIRST),
            test(HAS_BIT, NEW_NAMESPACE, 0, 1),
            answer(REFUSE),
            answer(ALLOW),
        ]);
    }
    steps.extend([
        test(IS_EQUAL, calls.socket, 0, 6),
        load(FIRST),
        test(IS_EQUAL, FAMILIES[0], 2, 0),
        test(IS_EQUAL, FAMILIES[1], 1, 0),
        test(IS_EQUAL, FAMILIES[2], 0, 1),
        answer(ALLOW),
        answer(REFUSE),
    ]);
    steps.extend([
        test(IS_EQUAL, calls.ioctl, 0, 4),
        load(SECOND),
        test(IS_EQUAL, TYPING[0], 1, 0),
        test(IS_EQUAL, TYPING[1], 0, 1),
        answer(REFUSE),
        answer(ALLOW),
    ]);
    steps
}

const fn load(from: u32) -> Step {
    step(LOAD, from, 0, 0)
}

const fn answer(value: u32) -> Step {
    step(ANSWER, value, 0, 0)
}

/// Goes on `yes` steps later when it holds, and `no` steps later when it does not.
const fn test(code: u16, value: u32, yes: u8, no: u8) -> Step {
    step(code, value, yes, no)
}

const fn step(code: u16, value: u32, yes: u8, no: u8) -> Step {
    Step { code, yes, no, value }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the filter as the kernel does. `None` when a step leads out of it.
    fn ask(calls: &Calls, processor: u32, call: u32, first: u32, second: u32) -> Option<u32> {
        let steps = steps(calls);
        let (mut at, mut held) = (0, 0);
        loop {
            let step = steps.get(at)?;
            let holds = match step.code {
                LOAD => {
                    held = match step.value {
                        CALL => call,
                        PROCESSOR => processor,
                        FIRST => first,
                        SECOND => second,
                        _ => return None,
                    };
                    at += 1;
                    continue;
                }
                ANSWER => return Some(step.value),
                IS_EQUAL => held == step.value,
                IS_AT_LEAST => held >= step.value,
                HAS_BIT => held & step.value != 0,
                _ => return None,
            };
            at += 1 + usize::from(if holds { step.yes } else { step.no });
        }
    }

    #[test]
    fn ways_out_are_refused_and_ordinary_calls_go_through() {
        for calls in [X86_64, AARCH64] {
            let ask = |call, first, second| ask(&calls, calls.processor, call, first, second);
            for call in calls.closed.iter().chain(&CLOSED) {
                assert_eq!(ask(*call, 0, 0), Some(REFUSE), "{call}");
            }
            for (family, expected) in [
                (1, REFUSE),
                (2, ALLOW),
                (10, ALLOW),
                (16, ALLOW),
                (38, REFUSE),
                (40, REFUSE),
            ] {
                assert_eq!(ask(calls.socket, family, 0), Some(expected), "{family}");
            }
            for flag in [0x1000_0000, 0x0002_0000, 0x1000_0011] {
                assert_eq!(ask(calls.unshare, flag, 0), Some(REFUSE));
                assert_eq!(ask(calls.clone, flag, 0), Some(REFUSE));
            }
            // What starting a process and starting a thread pass.
            for flags in [0x0120_0011, 0x003d_0f00] {
                assert_eq!(ask(calls.clone, flags, 0), Some(ALLOW));
            }
            assert_eq!(ask(CLONE3, 0, 0), Some(MISSING));
            assert_eq!(ask(calls.ioctl, 0, 0x5412), Some(REFUSE));
            assert_eq!(ask(calls.ioctl, 0, 0x541c), Some(REFUSE));
            assert_eq!(ask(calls.ioctl, 0, 0x5401), Some(ALLOW));
            assert_eq!(ask(1, 0, 0), Some(ALLOW));
        }
    }

    #[test]
    fn calls_made_for_another_processor_are_refused() {
        assert_eq!(ask(&X86_64, 0x4000_0003, 1, 0, 0), Some(REFUSE));
        assert_eq!(ask(&X86_64, X86_64.processor, 0x4000_0029, 1, 0), Some(REFUSE));
    }
}
