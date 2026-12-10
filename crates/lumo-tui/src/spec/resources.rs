//! Spec for resource identity. Design prose: `docs/design/search.md`.
//!
//! Nothing here exists yet: there is no `Resource`, no locator rendering and no git-aware
//! identification. The steps are claimed so `@pending` is honest — each scenario fails because the
//! identity is missing, never because a step went unclaimed.

use spedri::{Action, Line, World, pattern};

#[spedri::parser]
fn resource_steps(line: &Line) -> Option<Action> {
    let text = line.to_string();
    let setup = [
        // Not "the annotations are rendered": `annotations::rendered` owns that step, and a second
        // claim would make it ambiguous.
        "a hit whose only other copy is in a stash",
        "\"notes.md\" no longer exists on disk",
        "a project at \"/work/a-b\"",
        "a project at \"/work/a_b\"",
        "the resource is identified",
        "both are searched",
    ];
    if setup.contains(&&text[..]) {
        return Some(Box::new(|_world: &mut World| Ok(())));
    }
    for head in [
        "an annotation on resource ",
        "an annotation on session ",
        "an annotation on \"notes.md\" attached to entry ",
        "an annotation identified through ",
        "a hit in \"src/app.rs\" where ",
        "an annotation on \"notes.md\" attached to entry ",
    ] {
        // `{}` stops at whitespace and drops surrounding quotes, so tails that are several words or
        // quoted are matched as a prefix instead.
        let claimed = text.starts_with(head);
        if claimed {
            let head = head.to_string();
            return Some(Box::new(move |_world: &mut World| {
                Err(spedri::Failure::new(format!(
                    "no Resource and no annotation type exist, so nothing follows `{head}`"
                )))
            }));
        }
    }
    let checks = [
        "the locator says {}",
        "it is identified as {}",
        "the block names the attachment's hash",
        "the annotation records the repository root",
        "the annotation records the commit it was HEAD at",
        "it is not identified through the stash",
        "the annotation is attributed to this machine's device key",
        "it is not attributed to a Proton key",
        "each result carries its own absolute path",
        "the results are not merged",
    ];
    for head in checks {
        let claimed = if head.ends_with("{}") {
            pattern::<1>(head, line).is_some()
        } else {
            text == head
        };
        if claimed {
            let head = head.to_string();
            return Some(Box::new(move |_world: &mut World| {
                Err(spedri::Failure::new(format!(
                    "nothing identifies or renders a resource, so `{head}` cannot hold"
                )))
            }));
        }
    }
    None
}

spedri::scenarios!();
