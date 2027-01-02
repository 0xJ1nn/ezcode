use super::*;

fn parse(raw: &[&str]) -> Result<CliArgs, String> {
    parse_args(&raw.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>())
}

#[test]
fn parses_flags_and_subcommands_in_any_order() {
    let action = |raw: &[&str]| parse(raw).map(|args| args.action);
    assert_eq!(action(&["-p", "hello"]), Ok(CliAction::Print("hello".to_owned())));
    assert_eq!(action(&["hello", "-p"]), Ok(CliAction::Print("hello".to_owned())));
    assert_eq!(
        action(&["--print", "hi", "there"]),
        Ok(CliAction::Print("hi there".to_owned()))
    );
    assert_eq!(
        action(&["--json", "--mode=build", "hi"]),
        Ok(CliAction::Json("hi".to_owned()))
    );
    assert_eq!(action(&["--json", "-foo"]), Ok(CliAction::Json("-foo".to_owned())));
    for word in [
        "doctor", "update", "setup", "import", "server", "mcp", "schema", "usage", "stop", "run",
    ] {
        assert_eq!(
            action(&["-p", word]),
            Ok(CliAction::Print(word.to_owned())),
            "a prompt word that names a subcommand"
        );
    }
    assert_eq!(
        action(&["--json", "explain", "the", "schema", "and", "run", "doctor"]),
        Ok(CliAction::Json("explain the schema and run doctor".to_owned()))
    );
    assert_eq!(
        action(&["-y", "import", "--dry-run"]),
        Ok(CliAction::Import { dry_run: true })
    );
    assert_eq!(action(&["--mode", "ask", "doctor"]), Ok(CliAction::Doctor));
    assert_eq!(
        action(&["doctor", "--help"]),
        Ok(CliAction::Help(crate::output::HELP_DOCTOR))
    );
    let opened = parse(&["--mode", "ask", "-i", "fix the cart", "-c"]);
    let opened = opened.map(|args| (args.action, args.message, args.resume_latest));
    assert_eq!(opened, Ok((CliAction::Tui, Some("fix the cart".to_owned()), true)));
    assert_eq!(action(&["-p", "--help"]), Ok(CliAction::Help(HELP_GENERAL)));
    assert_eq!(action(&["--json", "--version"]), Ok(CliAction::Version));
    assert_eq!(action(&["server", "stop"]), Ok(CliAction::Server(ServerAction::Stop)));
    assert_eq!(action(&["acp"]), Ok(CliAction::Acp));
    assert_eq!(action(&["acp", "--setup"]), Ok(CliAction::SetupForEditor));
    assert!(action(&["acp", "--json"]).is_err());
    assert_eq!(action(&["mcp"]), Ok(CliAction::Mcp(McpAction::List)));
    assert_eq!(
        action(&["mcp", "allow", "update", "-y"]),
        Ok(CliAction::Mcp(McpAction::Allow("update".to_owned()))),
        "a server can have the name of a command"
    );
    let login = |browser| {
        let name = "docs".to_owned();
        Ok(CliAction::Mcp(McpAction::Login { name, browser }))
    };
    assert_eq!(action(&["mcp", "login", "docs"]), login(Browser::Open));
    assert_eq!(action(&["mcp", "login", "--no-browser", "docs"]), login(Browser::Print));
    assert!(action(&["mcp", "logout"]).is_err());
    assert!(action(&["mcp", "--no-browser"]).is_err());
    assert_eq!(action(&["hooks"]), Ok(CliAction::Hooks(HooksAction::List)));
    assert_eq!(
        action(&["hooks", "allow", "--yes"]),
        Ok(CliAction::Hooks(HooksAction::Allow))
    );
    assert!(action(&["hooks", "allow", "forget"]).is_err());
    assert_eq!(action(&["skills"]), Ok(CliAction::Skills(SkillsAction::List)));
    let add = SkillsAction::Add(vec!["a/b#v1".to_owned(), "update".to_owned()]);
    assert_eq!(
        action(&["skills", "add", "a/b#v1", "update", "-y"]),
        Ok(CliAction::Skills(add))
    );
    assert_eq!(
        action(&["skills", "update"]),
        Ok(CliAction::Skills(SkillsAction::Update(Vec::new())))
    );
    let browser = |arguments: &[&str]| match action(arguments) {
        Ok(CliAction::Browser(options)) => {
            Ok((options.program, options.time.map(|time| time.as_secs()), options.files))
        }
        Ok(other) => Err(format!("{other:?}")),
        Err(why) => Err(why),
    };
    let closed = ez_browser::Files::Closed;
    assert_eq!(browser(&["browser"]), Ok((None, Some(30), closed)));
    let all = browser(&["browser", "--time=0", "--files", "--browser", "/x"]);
    assert_eq!(all, Ok((Some("/x".into()), None, ez_browser::Files::Open)));
    assert!(browser(&["browser", "--time", "soon"]).is_err_and(|why| why.contains("--time")));
    assert!(browser(&["browser", "--model", "x/y"]).is_err());
    let raw = [
        "--json",
        "--model=x/y",
        "--motion=calm",
        "-r",
        "id",
        "--no-session",
        "--",
        "--x",
    ];
    let parsed = parse(&raw);
    assert!(parsed.is_ok_and(|args| args.action == CliAction::Json("--x".to_owned())
        && args.model.as_deref() == Some("x/y")
        && args.motion == Some(ez_protocol::Motion::Calm)
        && args.resume.as_deref() == Some("id")
        && args.no_session));
}

#[test]
fn prompt_and_print_flags_pair_in_either_order() {
    let action = |raw: &[&str]| parse(raw).map(|args| args.action);
    let hi = || Ok(CliAction::Print("hi".to_owned()));
    assert_eq!(action(&["--print", "-p", "hi"]), hi());
    assert_eq!(action(&["-p", "--print", "hi"]), hi());
    assert_eq!(action(&["--headless", "--prompt", "hi"]), hi());
    assert_eq!(action(&["--prompt", "hi", "--print"]), hi());
    assert_eq!(action(&["--prompt=hi"]), hi());
    assert_eq!(
        action(&["--prompt", "hi", "--json"]),
        Ok(CliAction::Json("hi".to_owned()))
    );
    assert_eq!(
        action(&["--headless", "hi", "there"]),
        Ok(CliAction::Print("hi there".to_owned()))
    );
}

#[test]
fn cwd_auto_approve_continue_and_no_agents_md_flags_parse() {
    let parsed = parse(&[
        "-C",
        "/tmp/work",
        "--auto-approve",
        "--continue",
        "--no-agents-md",
        "--prompt",
        "hi",
    ]);
    assert!(
        parsed.is_ok_and(|args| args.cwd.as_deref() == Some(std::path::Path::new("/tmp/work"))
            && args.auto_approve
            && args.resume_latest
            && args.no_agents_md
            && args.action == CliAction::Print("hi".to_owned()))
    );
    let yolo = parse(&["--cwd=/x", "--yolo", "-c", "--print", "hi"]);
    assert!(
        yolo.is_ok_and(|args| args.cwd.as_deref() == Some(std::path::Path::new("/x"))
            && args.auto_approve
            && args.resume_latest
            && args.action == CliAction::Print("hi".to_owned()))
    );
}

#[test]
fn usage_takes_json_and_days() {
    let parsed = parse(&["usage", "--json"]);
    assert!(parsed.is_ok_and(|args| args.action == CliAction::Usage && args.usage_json && args.usage_days.is_none()));
    let parsed = parse(&["usage", "--days", "30", "--json"]);
    assert!(parsed.is_ok_and(|args| args.action == CliAction::Usage && args.usage_days == Some(30)));
    assert_eq!(
        parse(&["usage", "--help"]).map(|args| args.action),
        Ok(CliAction::Help(crate::output::HELP_USAGE))
    );
    for (raw, needle) in [
        (&["usage"][..], "needs --json"),
        (&["usage", "--json", "--days", "no"], "whole number"),
        (&["--days", "3", "doctor"], "only valid with usage"),
        (&["usage", "--json", "--days", "3", "--days", "4"], "only be given once"),
    ] {
        let said = parse(raw).err().unwrap_or_default();
        assert!(said.contains(needle), "{raw:?}: {said}");
    }
}

#[test]
fn a_run_can_name_an_address_and_the_variable_of_its_key() {
    let parsed = parse(&[
        "-p",
        "--base-url=http://localhost:9000/v1",
        "--key-env",
        "LAB_KEY",
        "hi",
    ]);
    assert!(
        parsed.is_ok_and(|args| args.base_url.as_deref() == Some("http://localhost:9000/v1")
            && args.key_env.as_deref() == Some("LAB_KEY"))
    );
}

#[test]
fn a_bare_model_id_keeps_the_configured_provider() {
    let parsed = parse(&["--model", "my-model", "-p", "hi"]);
    assert!(parsed.is_ok_and(|args| args.model.as_deref() == Some("my-model")));
}

#[test]
fn a_refused_key_is_not_repeated() {
    let said = parse(&["--api-key=secret"]).err().unwrap_or_default();
    assert!(!said.contains("secret"), "{said}");
}

#[test]
fn leading_global_flags_work_before_standalone_subcommands_and_mcp_login() {
    let acp = parse(&["--look", "term16", "acp"]);
    assert!(acp.is_ok_and(|a| a.action == CliAction::Acp && a.look == Some(Look::Term16)));

    let setup = parse(&["--look", "void", "acp", "--setup"]);
    assert!(setup.is_ok_and(|a| a.action == CliAction::SetupForEditor && a.look == Some(Look::Void)));

    let login = parse(&["-C", "/x", "login", "openai"]);
    assert!(login.is_ok_and(|a| {
        a.cwd.as_deref() == Some(std::path::Path::new("/x"))
            && a.action
                == CliAction::Auth(AuthAction::Login {
                    provider: "openai".to_owned(),
                    browser: Browser::Open,
                })
    }));

    let login_nb = parse(&["--no-browser", "login", "openai"]);
    assert!(login_nb.is_ok_and(|a| {
        a.action
            == CliAction::Auth(AuthAction::Login {
                provider: "openai".to_owned(),
                browser: Browser::Print,
            })
    }));

    let logout = parse(&["-C", "/x", "logout", "openai"]);
    assert!(logout.is_ok_and(|a| a.action == CliAction::Auth(AuthAction::Logout("openai".to_owned()))));

    let browser = parse(&["--yes", "browser"]);
    assert!(browser.is_ok_and(|a| a.yes && matches!(a.action, CliAction::Browser(_))));

    let mcp_nb = parse(&["--no-browser", "mcp", "login", "docs"]);
    assert_eq!(
        mcp_nb.map(|a| a.action),
        Ok(CliAction::Mcp(McpAction::Login {
            name: "docs".to_owned(),
            browser: Browser::Print,
        }))
    );

    assert!(parse(&["--no-browser", "doctor"]).is_err());
    assert_eq!(
        parse(&["-p", "login"]).map(|a| a.action),
        Ok(CliAction::Print("login".to_owned()))
    );
    assert_eq!(
        parse(&["--json", "acp"]).map(|a| a.action),
        Ok(CliAction::Json("acp".to_owned()))
    );
}

#[test]
fn help_lists_login_logout_yes_commands_and_actual_setup_steps() {
    assert!(HELP_GENERAL.contains("ez login"));
    assert!(HELP_GENERAL.contains("ez logout"));
    assert!(HELP_GENERAL.contains("hooks allow"));
    assert!(HELP_GENERAL.contains("skills"));
    assert!(crate::output::HELP_SETUP.contains("Look, Model, Permissions and Start"));
    assert!(!crate::output::HELP_SETUP.contains("Provider"));
}

#[test]
fn rejects_bad_arguments() {
    let cases: &[(&[&str], &str)] = &[
        (&["--not-a-flag"], "unknown argument"),
        (&["-p", "--json", "hi"], "either -p or --json"),
        (&["-p", "-p", "hi"], "only be given once"),
        (&["--print", "--print", "hi"], "only be given once"),
        (&["hi"], "unknown argument"),
        (&["doctor", "-p", "hi"], "cannot combine"),
        (&["doctor", "update"], "two subcommands"),
        (&["--no-session", "doctor"], "only valid with -p"),
        (&["--dry-run", "doctor"], "only valid with import"),
        (&["server", "stop", "run"], "takes one of"),
        (&["skills", "add"], "name a repository"),
        (&["skills", "remove"], "name the skill"),
        (&["skills", "find"], "takes `add <address>"),
        (&["mcp", "forget"], "name the MCP server"),
        (&["mcp", "start"], "`login` or `logout`"),
        (&["mcp", "allow", "a", "b"], "one MCP server at a time"),
        (&["run"], "only valid after `server`"),
        (&["-r"], "needs a session id"),
        (&["--prompt"], "needs a prompt string"),
        (&["--prompt", ""], "needs a prompt string"),
        (&["--cwd"], "needs a folder"),
        (&["-C"], "needs a folder"),
        (&["-c", "-r", "id"], "either --resume or --continue"),
        (&["--model"], "needs provider/model"),
        (&["--model="], "needs provider/model"),
        (&["--model", ""], "needs provider/model"),
        (&["--model", "a/b", "--model", "c/d"], "may only be given once"),
        (&["--model", "lab/"], "provider/id"),
        (&["--model", "/model"], "provider/id"),
        (&["--model", "/"], "provider/id"),
        (&["-m", "lab/"], "provider/id"),
        (&["-r", "a", "--resume=b"], "may only be given once"),
        (&["-p", ""], "needs a prompt string"),
        (&["-p", "  "], "needs a prompt string"),
        (&["-i"], "needs a message"),
        (&["-i", "  "], "needs a message"),
        (&["-i", "a", "--interactive=b"], "may only be given once"),
        (&["-i", "a", "-p", "b"], "opens the app"),
        (&["-i", "a", "doctor"], "opens the app"),
        (&["--yes=1"], "does not take a value"),
        (&["--auto-approve=1"], "does not take a value"),
        (&["--no-agents-md=1"], "does not take a value"),
        (&["--base-url"], "needs an address"),
        (&["--key-env", "a b"], "name of an environment variable"),
        (&["--api-key", "secret"], "--key-env"),
        (&["--api-key=secret"], "--key-env"),
    ];
    for (raw, needle) in cases {
        let said = parse(raw).err().unwrap_or_default();
        assert!(said.contains(needle), "{raw:?}: {said}");
    }
}

#[test]
fn parses_pair_subcommands_and_flags() {
    use super::PairAction;

    assert_eq!(
        parse(&["pair"]).map(|args| args.action),
        Ok(CliAction::Pair(PairAction::Start { bind: None, host: None }))
    );
    assert_eq!(
        parse(&["pair", "--bind", "0.0.0.0:49210", "--host=192.168.1.9"]).map(|args| args.action),
        Ok(CliAction::Pair(PairAction::Start {
            bind: Some("0.0.0.0:49210".to_owned()),
            host: Some("192.168.1.9".to_owned()),
        }))
    );
    assert_eq!(
        parse(&["pair", "list"]).map(|args| args.action),
        Ok(CliAction::Pair(PairAction::List))
    );
    assert_eq!(
        parse(&["pair", "revoke", "dev-1"]).map(|args| args.action),
        Ok(CliAction::Pair(PairAction::Revoke("dev-1".to_owned())))
    );
    assert!(matches!(
        parse(&["pair", "--help"]).map(|args| args.action),
        Ok(CliAction::Help(text)) if text.contains("ez pair revoke")
    ));
    assert!(parse(&["pair", "revoke"]).is_err());
    assert!(parse(&["pair", "list", "extra"]).is_err());
    assert!(parse(&["pair", "--unknown"]).is_err());
}
