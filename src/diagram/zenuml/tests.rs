// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn refuses_ambiguous_or_oversized_participants_before_translation() {
    let exact = "x".repeat(crate::MAX_WIDTH);
    assert_eq!(clean_ident(1, &exact).unwrap(), exact);
    let src = format!("zenuml\n@Starter({exact}x)\nB.run()");
    assert!(zenuml(&src).unwrap_err().contains("canvas width"));
    assert!(
        zenuml("zenuml\n\"A B\"->A_B: hello")
            .unwrap_err()
            .contains("alias")
    );
    let text = zenuml("zenuml\nA as \"A B\"\nA->A_B: hello")
        .unwrap()
        .text();
    assert!(text.contains("A B") && text.contains("A_B"));
}

#[test]
fn renders_participants_annotators_sync_async_and_control_blocks() {
    let src = "\
zenuml
  title Order Flow
  // participants and aliases
  @Actor Alice
  B as \"Bob\"
  C
  Alice->B: \"hi // keep\"
  @return
  B->Alice: ok
  res = C.check() {
while(retry) {
  selfPing() { return }
}
  }
  Item x = new Store(1) { return done }
";
    let text = mermaid(src).unwrap().text();
    for needle in [
        "Order Flow",
        "Alice",
        "Bob",
        "hi // keep",
        "check()",
        "retry",
        "Store",
        "done",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
}

#[test]
fn renders_if_else_try_catch_finally_opt_par_and_max_width() {
    let src = "\
zenuml
  Client->A.start() {
if(a) {
  B.one()
} else if(b) {
  B.two()
} else {
  B.three()
}
try {
  opt { B.maybe() }
} catch(e) {
  B.recover()
} finally {
  par {
    B.p1()
    B.p2()
  }
}
  }
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    for needle in [
        "alt a", "else b", "opt", "catch(e)", "finally", "par", "and",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    let narrow = mermaid_with_max_width(src, 40).unwrap();
    assert!(narrow.width() <= 40);
}

#[test]
fn branches_stay_in_their_own_calls_and_parallel_sections() {
    let text = zenuml(
        "zenuml\npar {\n if (ok(a)) { B.one(); B.two() } else { B.three() }\n\
         A.run() { B.four(); B.five() }\n}\n\
         try { B.six() } catch (e) { B.seven() } finally { B.eight() }",
    )
    .unwrap()
    .text();
    assert_eq!(text.matches("[and]").count(), 1, "{text}");
    for label in [
        "one()",
        "two()",
        "three()",
        "five()",
        "else catch (e)",
        "finally",
    ] {
        assert!(text.contains(label), "{label} missing in {text}");
    }
    assert!(!text.contains("else finally"));
}

#[test]
fn cleanup_follows_the_alternatives_and_contractions_do_not_hide_messages() {
    let mut tr = Translator::default();
    tr.line(
        1,
        "try { A.run() } catch(e) { B.recover() } finally { C.close() }",
    )
    .unwrap();
    let steps: Vec<_> = tr.statements.iter().map(|(_, s)| s.as_str()).collect();
    assert!(steps.windows(2).any(|pair| pair == ["end", "finally"]));
    let src = "zenuml\nA->B: don't retry; B->A: ok";
    let text = zenuml(src).unwrap().text();
    assert!(text.contains("don't retry") && text.contains("ok"));
    assert!(!text.contains("; B->A"));
}

#[test]
fn quoted_punctuation_stays_in_the_message() {
    let text = zenuml(
        r#"zenuml
@Starter(Alice)
B as 'Bob; Bill'
Alice->B.send("url: http://x") {
  log("v1.0 -> v1.1")
  B->Alice: "a; \"b\" // {ok}" // discard
  Alice->B: 'https://x'
}"#,
    )
    .unwrap()
    .text();
    for label in [
        "Bob; Bill",
        "send(",
        "http://x",
        "v1.0 -> v1.1",
        "a;",
        "// {ok}",
        "https://x",
    ] {
        assert!(text.contains(label), "{label} missing in {text}");
    }
    assert!(!text.contains("discard") && !text.contains("Client"));
}

#[test]
fn explicit_return_replaces_the_assignment_reply() {
    let mut tr = Translator {
        caller: "Client".into(),
        ..Translator::default()
    };
    tr.line(7, "x = A.run() { if(ok) { return y } }").unwrap();
    tr.line(8, "A->B: next { return ok }").unwrap();
    tr.line(9, "@reply; C->A: done; C->B: finish").unwrap();
    let messages: Vec<_> = tr
        .statements
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Client->>A: run()",
            "alt ok",
            "A-->>Client: y",
            "end",
            "A->>B: next",
            "B-->>A: ok",
            "C-->>A: done",
            "C->>B: finish"
        ]
    );
    assert_eq!(tr.caller, "Client");
}

#[test]
fn only_a_matching_explicit_reply_replaces_the_assignment() {
    for (message, implicit) in [
        ("@reply; B->Alice: done", false),
        ("@return; B->Audit: done", true),
        ("@reply; Audit->Alice: done", true),
        ("B->Alice: done", true),
    ] {
        let mut tr = Translator::default();
        tr.line(1, "@Starter(Alice)").unwrap();
        tr.line(2, &format!("x = B.run() {{ {message} }}")).unwrap();
        let replies: Vec<_> = tr.statements.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(replies.contains(&"B-->>Alice: x"), implicit);
        assert_eq!(replies.iter().filter(|s| s.ends_with(": done")).count(), 1);
    }
}

#[test]
fn replies_require_a_call_and_method_arguments_must_balance() {
    let empty = zenuml("zenuml\n@Starter()\nB.run()").unwrap_err();
    assert!(empty.contains("Line 2: invalid zenuml participant"));
    let src = "zenuml\n@Starter(Alice)\nB.run()\nreturn done";
    assert!(zenuml(src).unwrap_err().contains("Line 4: return outside"));
    for call in ["A.run(", "A.run)", "A.()", "A.m())", "A->B.m(", "A->B.()"] {
        let err = zenuml(&format!("zenuml\n{call}")).unwrap_err();
        assert!(
            err.contains("Line 2: invalid zenuml method"),
            "{call}: {err}"
        );
    }
    let mut tr = Translator::default();
    tr.line(1, "@Starter(Alice)").unwrap();
    tr.line(2, r#"B.run(f(")"), '(') { return done }"#).unwrap();
    assert_eq!(tr.statements.last().unwrap().1, "B-->>Alice: done");
    tr.line(3, "Receipt item = new Receipt(1)").unwrap();
    assert_eq!(tr.statements.last().unwrap().1, "Receipt-->>Alice: item");
}

#[test]
fn only_the_outer_quotes_delimit_a_name_or_alias() {
    let bad = "zenuml\n\"'A'\"->A: hi";
    assert!(zenuml(bad).unwrap_err().contains("use an alias"));
    let src = "zenuml\nA as \"James'\"\nB as '\"Bill\"'\nA->B: hi";
    let text = zenuml(src).unwrap().text();
    assert!(text.contains("James'"));
    assert!(text.contains("\"Bill\""));
    assert_eq!(clean_ident(1, " 'Ann' ").unwrap(), "Ann");
    assert_eq!(clean_ident(1, " \"Ben\" ").unwrap(), "Ben");
}

#[test]
fn unclosed_quotes_cannot_swallow_later_messages() {
    for text in [
        r#"A->B: "unfinished; B->A: ok"#,
        "A->B: 'unfinished; B->A: ok",
        r#"A->B: "escaped\"; B->A: ok"#,
        r#"A->B: 12" display; B->A: ok"#,
        r#"A as "unfinished"#,
    ] {
        assert_eq!(
            zenuml(&format!("zenuml\n{text}")).unwrap_err(),
            "Line 2: unclosed zenuml quote",
            "{text}"
        );
    }
    let src = r#"zenuml
A->B: "12\" display"; B->A: ok // "ignored"#;
    let text = zenuml(src).unwrap().text();
    assert!(text.contains("display"));
    assert!(text.contains("ok"));
}

#[test]
fn single_slashes_and_alias_punctuation_preserve_the_next_message() {
    let mut tr = Translator::default();
    tr.line(
        1,
        r#"A as "Billing (v1.0)"; A->B: 3/4 full; B->A: ok // note"#,
    )
    .unwrap();
    assert_eq!(
        tr.statements,
        [
            (1, "participant A as Billing (v1.0)".to_owned()),
            (1, "A->>B: 3/4 full".to_owned()),
            (1, "B->>A: ok".to_owned()),
        ]
    );
}

#[test]
fn accepts_exactly_the_statement_limit_before_refusing_the_next_line() {
    let mut tr = Translator::default();
    let limit = super::super::Budget::STRICT.max_statements;
    tr.line(2, &"A;".repeat(limit)).unwrap();
    assert_eq!(tr.statements.len(), limit);
    assert_eq!(
        tr.line(3, "B").unwrap_err(),
        "Line 3: too many zenuml statements"
    );
}

#[test]
fn stops_incomplete_messages_before_sequence_translation() {
    for text in ["->B: hi", "A->: hi", "A->B:"] {
        assert_eq!(
            Translator::default().line(2, text).unwrap_err(),
            "Line 2: incomplete zenuml message",
            "{text}"
        );
    }
    for text in [".run()", "A."] {
        assert_eq!(
            Translator::default().line(2, text).unwrap_err(),
            "Line 2: empty zenuml method or participant",
            "{text}"
        );
    }
}

#[test]
fn rejects_invalid_zenuml_inputs() {
    for bad in [
        "flowchart LR\n  A-->B",
        "zenuml\n",
        "zenuml\n  }",
        "zenuml\n  A.call() {\n  B.sub()",
        "zenuml\n  bad participant name",
        "zenuml\n  ->B: hi",
        "zenuml\n  A->: hi",
        "zenuml\n  A->.run()",
        "zenuml\n  A->B",
        "zenuml\n  @reply",
        "zenuml\n  @reply\n  B.done()",
        "zenuml\n  @reply\n  return A->B: done",
        "zenuml\n  A->B: hi\n  @reply\n  C",
        "zenuml\n  A->B: hi\n  @reply\n  C as \"X->Y\"",
        "zenuml\n  A->B: hi\n  @reply\n  title X->Y\n  C->B: hi",
        "zenuml\n  @reply\n  @return\n  C->B: hi",
        "zenuml\n  A.run() { @reply }\n  C->B: hi",
        "zenuml\n  A.run() { return x { }",
        "zenuml\n  title Hello {\n  A.run()",
        "zenuml\n  @Starter(A) {\n  A.run()",
        "zenuml\n  x = A.run() { @Starter(B); return ok }",
        "zenuml\n  x = A.run() { @Starter(B) }",
        "zenuml\n  par { @Starter(B); A.run() }",
        "zenuml\n  A as Alice {\n  A.run()",
        "zenuml\n  if (a)) { A.m() }",
        "zenuml\n  if ((a) { A.m() }",
        "zenuml\n  A.run() { if (ok) { B.m() } } else { B.n() }",
        "zenuml\n  try { A.m() } catch(e { B.n() }",
        "zenuml\n  par { title Inside }",
        "zenuml\n  who { A.m() }",
        "zenuml\n  A.() { } else { }",
        "zenuml\n  .m()",
        "zenuml\n  loop { A.x() } catch { B.x() }",
    ] {
        assert!(zenuml(bad).is_err(), "{bad:?}");
    }
    let many = format!(
        "zenuml\n{}",
        "A;".repeat(super::super::Budget::STRICT.max_statements + 1)
    );
    assert!(zenuml(&many).unwrap_err().contains("Line 2: too many"));
}
