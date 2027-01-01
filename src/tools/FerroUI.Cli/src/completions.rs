//! Shell completion generators (`bash`, `zsh`, `fish`, `powershell`).

/// Supported completion shells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
}

impl Shell {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bash" => Ok(Self::Bash),
            "zsh" => Ok(Self::Zsh),
            "fish" => Ok(Self::Fish),
            "powershell" | "pwsh" | "ps1" => Ok(Self::PowerShell),
            other => Err(format!(
                "unknown shell `{other}` (expected: bash, zsh, fish, powershell)"
            )),
        }
    }
}

/// Emit a complete, zero-dependency completion script for `shell`.
pub fn generate_completions(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash => BASH_COMPLETIONS,
        Shell::Zsh => ZSH_COMPLETIONS,
        Shell::Fish => FISH_COMPLETIONS,
        Shell::PowerShell => POWERSHELL_COMPLETIONS,
    }
}

const BASH_COMPLETIONS: &str = r#"_ferroui_completions() {
    local cur prev words cword
    COMPREPLY=()
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"

    local commands="doctor setup init add sync-workspace update config completions mcp help"
    if [[ ${COMP_CWORD} -eq 1 ]]; then
        COMPREPLY=( $(compgen -W "${commands} --help --version" -- "${cur}") )
        return 0
    fi

    case "${COMP_WORDS[1]}" in
        doctor)
            COMPREPLY=( $(compgen -W "--target --renderer --interop --signing --cross --check-network --strict --json --markdown --copy --verbose --fix --dry-run --yes --help" -- "${cur}") )
            ;;
        setup)
            COMPREPLY=( $(compgen -W "--gui --browser --cli --target --reset --non-interactive --dry-run --yes --help" -- "${cur}") )
            ;;
        init)
            COMPREPLY=( $(compgen -W "--template --theme --renderer --mode --dir --ferroui-path --no-git --yes --json --help" -- "${cur}") )
            ;;
        add)
            COMPREPLY=( $(compgen -W "view control window user-control templated-control styles resource-dictionary target" -- "${cur}") )
            ;;
        sync-workspace)
            COMPREPLY=( $(compgen -W "--check --ferroui-path --help" -- "${cur}") )
            ;;
        update)
            COMPREPLY=( $(compgen -W "--check --channel --version --allow-downgrade --force --manifest-url --json --help" -- "${cur}") )
            ;;
        config)
            COMPREPLY=( $(compgen -W "get set list path reset --json --help" -- "${cur}") )
            ;;
        completions)
            COMPREPLY=( $(compgen -W "bash zsh fish powershell" -- "${cur}") )
            ;;
        mcp)
            COMPREPLY=( $(compgen -W "--allow-write --help" -- "${cur}") )
            ;;
    esac
}
complete -F _ferroui_completions ferroui
"#;

const ZSH_COMPLETIONS: &str = r#"#compdef ferroui

_ferroui() {
    local -a commands
    commands=(
        'doctor:Diagnose host toolchains, SDKs, renderers, and signing'
        'setup:Launch the guided 6-step setup wizard'
        'init:Scaffold a new FerroUI project'
        'add:Add a view, control, XAML item, or platform target'
        'sync-workspace:Sync submodule workspace Cargo.toml blocks'
        'update:Check for and apply signed ferroui CLI updates'
        'config:Inspect or edit global config.toml defaults'
        'completions:Generate shell completion scripts'
        'mcp:Run standalone stdio MCP server'
    )
    _arguments -C \
        '(-h --help)'{-h,--help}'[Show help]' \
        '(-V --version)'{-V,--version}'[Show version]' \
        '1:command:->cmd' \
        '*::arg:->args'

    case "$state" in
        cmd)
            _describe -t commands 'ferroui command' commands
            ;;
        args)
            case "$words[1]" in
                doctor) _arguments '--target[Target filter]:target:(all desktop macos windows linux ios android browser headless)' '--renderer[Renderer]:renderer:(skia vello vello-hybrid vello-gpu progpu progpu-rust quartz d2d)' '--interop' '--signing' '--cross' '--check-network' '--strict' '--json' '--markdown' '--copy' '--verbose' '--fix' '--dry-run' '--yes' ;;
                setup) _arguments '--gui' '--browser' '--cli' '--target:target:(all desktop macos windows linux ios android browser headless)' '--reset' '--non-interactive' '--dry-run' '--yes' ;;
                init) _arguments '--template:template:(rsx builders xaml-mvvm xaml-codebehind cross-platform control-lib)' '--theme:theme:(fluent winui3 material3 macos26 simple)' '--renderer:renderer:(skia vello vello-hybrid vello-gpu progpu progpu-rust quartz d2d)' '--mode:mode:(crates submodule)' '--dir:dir:_directories' '--no-git' '--yes' '--json' ;;
                add) _arguments '1:kind:(view control window user-control templated-control styles resource-dictionary target)' ;;
                update) _arguments '--check' '--channel:channel:(stable nightly)' '--version:semver:' '--allow-downgrade' '--force' '--json' ;;
                config) _arguments '1:action:(get set list path reset)' '--json' ;;
                completions) _arguments '1:shell:(bash zsh fish powershell)' ;;
                mcp) _arguments '--allow-write' ;;
            esac
            ;;
    esac
}
_ferroui "$@"
"#;

const FISH_COMPLETIONS: &str = r#"complete -c ferroui -f
complete -c ferroui -n "__fish_use_subcommand" -a "doctor" -d "Diagnose FerroUI environment"
complete -c ferroui -n "__fish_use_subcommand" -a "setup" -d "Guided setup wizard"
complete -c ferroui -n "__fish_use_subcommand" -a "init" -d "Scaffold a new FerroUI project"
complete -c ferroui -n "__fish_use_subcommand" -a "add" -d "Add view, control, XAML item, or target"
complete -c ferroui -n "__fish_use_subcommand" -a "sync-workspace" -d "Sync submodule Cargo.toml"
complete -c ferroui -n "__fish_use_subcommand" -a "update" -d "Self-update ferroui CLI"
complete -c ferroui -n "__fish_use_subcommand" -a "config" -d "Manage global config.toml"
complete -c ferroui -n "__fish_use_subcommand" -a "completions" -d "Generate shell completions"
complete -c ferroui -n "__fish_use_subcommand" -a "mcp" -d "Run stdio MCP server"
complete -c ferroui -n "__fish_seen_subcommand_from completions" -a "bash zsh fish powershell"
complete -c ferroui -n "__fish_seen_subcommand_from config" -a "get set list path reset"
complete -c ferroui -n "__fish_seen_subcommand_from add" -a "view control window user-control templated-control styles resource-dictionary target"
"#;

const POWERSHELL_COMPLETIONS: &str = r#"Register-ArgumentCompleter -Native -CommandName ferroui -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $commands = @('doctor', 'setup', 'init', 'add', 'sync-workspace', 'update', 'config', 'completions', 'mcp')
    $elements = $commandAst.CommandElements
    if ($elements.Count -le 2) {
        $commands | Where-Object { $_ -like "$wordToComplete*" } | ForEach-Object {
            [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
        }
    }
}
"#;
