//! Which language a file is in, as the Language Server Protocol names it
//! (its `languageId`), by the file's name: what picks the server that
//! knows the file, apart from the grammars the editor draws code with
//! (see [`crate::language`]), so that a language with a server and no
//! grammar, such as Go, is known to its server all the same.

use std::path::Path;

/// The languages of the files known by more of their name than its last
/// extension, which other languages share: each by what its files' names
/// end with.
const BY_ENDING: &[(&str, &str)] = &[
    (".tfcomponent.hcl", "terraform-stack"),
    (".tfdeploy.hcl", "terraform-deploy"),
    (".tftest.hcl", "terraform-test"),
    (".tfmock.hcl", "terraform-mock"),
    (".tfquery.hcl", "terraform-search"),
    (".policy.hcl", "terraform-policy"),
    (".policytest.hcl", "terraform-policytest"),
];

/// The language of the file named `name` in [`BY_ENDING`], if it is there.
fn by_ending(name: &str) -> Option<&'static str> {
    BY_ENDING
        .iter()
        .find(|(ending, _)| name.ends_with(ending))
        .map(|(_, id)| *id)
}

/// The language of the file at `path`, as the protocol names it, if Cox
/// knows it: the names the protocol lists, and for a language it does
/// not list, such as TOML or Zig, the name its servers go by.
#[must_use]
pub fn id_of(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    let id = match name {
        "Cargo.lock" | "uv.lock" | "poetry.lock" => "toml",
        "Dockerfile" | "Containerfile" => "dockerfile",
        "Makefile" | "makefile" | "GNUmakefile" => "makefile",
        ".bashrc" | ".bash_profile" | ".profile" | ".zshrc" => "shellscript",
        _ if let Some(id) = by_ending(name) => id,
        _ => match name.rsplit_once('.')?.1 {
            "rs" => "rust",
            "py" | "pyi" => "python",
            "js" | "mjs" | "cjs" => "javascript",
            "jsx" => "javascriptreact",
            "ts" | "mts" | "cts" => "typescript",
            "tsx" => "typescriptreact",
            "go" => "go",
            "c" | "h" => "c",
            "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => "cpp",
            "m" => "objective-c",
            "mm" => "objective-cpp",
            "java" => "java",
            "kt" | "kts" => "kotlin",
            "scala" | "sc" => "scala",
            "cs" => "csharp",
            "fs" | "fsi" | "fsx" => "fsharp",
            "swift" => "swift",
            "dart" => "dart",
            "rb" => "ruby",
            "php" => "php",
            "pl" | "pm" => "perl",
            "lua" => "lua",
            "zig" => "zig",
            "hs" => "haskell",
            "ml" | "mli" => "ocaml",
            "ex" | "exs" => "elixir",
            "erl" | "hrl" => "erlang",
            "clj" | "cljs" | "cljc" | "edn" => "clojure",
            "r" | "R" => "r",
            "nix" => "nix",
            "sh" | "bash" | "zsh" => "shellscript",
            "ps1" => "powershell",
            "sql" => "sql",
            "html" | "htm" => "html",
            "css" => "css",
            "scss" => "scss",
            "less" => "less",
            "vue" => "vue",
            "svelte" => "svelte",
            "xml" => "xml",
            "json" | "jsonc" => "json",
            "yaml" | "yml" => "yaml",
            "toml" => "toml",
            "qnt" => "quint",
            "tf" => "terraform",
            "tfvars" => "terraform-vars",
            "md" | "markdown" => "markdown",
            "tex" => "latex",
            _ => return None,
        },
    };
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_file_by_its_name() {
        let of = |path: &str| id_of(Path::new(path));
        assert_eq!(of("crates/cox/src/main.rs"), Some("rust"));
        assert_eq!(of("app/main.go"), Some("go"));
        assert_eq!(of("web/App.tsx"), Some("typescriptreact"));
        assert_eq!(of("deploy.sh"), Some("shellscript"));
        assert_eq!(of("Cargo.lock"), Some("toml"));
        assert_eq!(of("Makefile"), Some("makefile"));
        assert_eq!(of("specs/order/verify.qnt"), Some("quint"));
        assert_eq!(of("LICENSE"), None);
        assert_eq!(of("notes.txt"), None);
    }

    #[test]
    fn knows_terraform_s_files_by_more_than_their_last_extension() {
        let of = |path: &str| id_of(Path::new(path));
        assert_eq!(of("lab/main.tf"), Some("terraform"));
        assert_eq!(of("terraform.tfvars"), Some("terraform-vars"));
        assert_eq!(of("prod.auto.tfvars"), Some("terraform-vars"));
        assert_eq!(of("net.tfcomponent.hcl"), Some("terraform-stack"));
        assert_eq!(of("prod.tfdeploy.hcl"), Some("terraform-deploy"));
        assert_eq!(of("tests/run.tftest.hcl"), Some("terraform-test"));
        assert_eq!(of("aws.tfmock.hcl"), Some("terraform-mock"));
        assert_eq!(of("list.tfquery.hcl"), Some("terraform-search"));
        assert_eq!(of("cost.policy.hcl"), Some("terraform-policy"));
        assert_eq!(of("cost.policytest.hcl"), Some("terraform-policytest"));
        // Terraform's server is not to be sent its files written as JSON.
        assert_eq!(of("main.tf.json"), Some("json"));
        assert_eq!(of("terraform.tfvars.json"), Some("json"));
        assert_eq!(of(".terraform.lock.hcl"), None);
        assert_eq!(of("config.hcl"), None);
    }
}
