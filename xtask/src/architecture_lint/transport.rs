//! Follow declared production modules so standalone process fixtures do not
//! enter the debt budget. File names alone never grant a test exemption.

use super::{is_test_only, AdminDebtVisitor, SqlxImports};
use anyhow::{ensure, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use syn::{visit::Visit, Item, Lit, Meta};

pub(super) fn scan(workspace: &Path) -> Result<BTreeMap<String, usize>> {
    let root = workspace
        .join("crates/ersatzrs-web/src/transport")
        .canonicalize()?;
    let mut pending = vec![root.join("mod.rs")];
    let mut visited = BTreeSet::new();
    let mut counts = BTreeMap::new();
    while let Some(file) = pending.pop() {
        let path = file
            .canonicalize()
            .with_context(|| format!("resolve {}", file.display()))?;
        let relative = path
            .strip_prefix(&root)
            .context("transport module outside its source tree")?;
        if !visited.insert(path.clone()) {
            continue;
        }
        let syntax = syn::parse_file(&fs::read_to_string(&path)?)
            .with_context(|| format!("parse {}", path.display()))?;
        if is_test_only(&syntax.attrs) {
            continue;
        }
        let name = relative.to_string_lossy().replace('\\', "/");
        let pools = check(&name, &syntax)?;
        if pools > 0 {
            counts.insert(name, pools);
        }
        let parent = path.parent().context("missing module parent")?;
        let module_dir = if path.ends_with("mod.rs") {
            parent.to_owned()
        } else {
            path.with_extension("")
        };
        children(&syntax.items, parent, &module_dir, &mut pending)?;
    }
    Ok(counts)
}

fn children(
    items: &[Item],
    path_dir: &Path,
    module_dir: &Path,
    pending: &mut Vec<PathBuf>,
) -> Result<()> {
    for item in items {
        let Item::Mod(module) = item else { continue };
        if is_test_only(&module.attrs) {
            continue;
        }
        let mut dir = module_dir.join(module.ident.to_string());
        let explicit = module
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("path"));
        if let Some(attr) = explicit {
            let Meta::NameValue(meta) = &attr.meta else {
                anyhow::bail!("invalid module path")
            };
            let syn::Expr::Lit(syn::ExprLit {
                lit: Lit::Str(value),
                ..
            }) = &meta.value
            else {
                anyhow::bail!("expected literal module path")
            };
            dir = path_dir.join(value.value());
        }
        if let Some((_, nested)) = &module.content {
            children(nested, &dir, &dir, pending)?;
        } else if explicit.is_some() {
            pending.push(dir);
        } else if dir.with_extension("rs").is_file() {
            pending.push(dir.with_extension("rs"));
        } else {
            pending.push(dir.join("mod.rs"));
        }
    }
    Ok(())
}

fn check(name: &str, file: &syn::File) -> Result<usize> {
    let mut visitor = AdminDebtVisitor::new(SqlxImports::from_file(file));
    visitor.visit_file(file);
    ensure!(
        visitor.direct_admin_sql == 0,
        "transport/{name}: move direct SQL to infrastructure"
    );
    ensure!(
        visitor.row_decode_default == 0 && !visitor.raw_row_access && !visitor.imports.row_imported,
        "transport/{name}: move persisted row decoding to infrastructure"
    );
    Ok(visitor.raw_admin_pool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture_lint::{compare_counts, DebtCounts};

    #[test]
    fn production_modules_include_renamed_paths_and_development_routes() {
        let syntax: syn::File = syn::parse_quote! {
            #[path = "real_tests.rs"] mod routed;
            #[cfg(feature = "development-routes")] mod dev;
            mod nested { #[path = "child.rs"] mod custom; }
            #[cfg(all(test, unix))] #[path = "fixture.rs"] mod helper;
        };
        let mut files = Vec::new();
        children(
            &syntax.items,
            Path::new("root"),
            Path::new("root"),
            &mut files,
        )
        .unwrap();
        assert_eq!(
            files,
            [
                PathBuf::from("root/real_tests.rs"),
                PathBuf::from("root/dev/mod.rs"),
                PathBuf::from("root/nested/child.rs"),
            ]
        );
    }

    #[test]
    fn transport_rejects_sql_and_silent_row_decoding_even_without_pool_fields() {
        for source in [
            r#"fn load() { sqlx::query("SELECT 1"); }"#,
            r#"use sqlx::query_as as read; fn load() { read("SELECT 1"); }"#,
            r#"use sqlx as db; fn load() { db::raw_sql("SELECT 1"); }"#,
            r#"use sqlx::*; fn load() { query_scalar!("SELECT 1"); }"#,
            r#"use sqlx::Executor as E; fn load() { E::execute(p, sql); }"#,
            r#"fn load() { p.fetch_one("SELECT 1"); }"#,
            r#"fn load() { row.try_get("Language").unwrap_or_default(); }"#,
            r#"fn load() { row.try_get::<String, _>(column)?; }"#,
            "use sqlx::Row as Read; fn load() { Read::get(row, column); }",
            "fn load(row: &sqlx::sqlite::SqliteRow) { row.get(column); }",
        ] {
            let file = syn::parse_file(source).unwrap();
            assert!(check("hdhr/lineup.rs", &file).is_err(), "{source}");
        }
    }

    #[test]
    fn transport_pool_budget_is_per_file_and_must_follow_reductions() {
        let file: syn::File = syn::parse_quote! {
            use sqlx::SqlitePool as Database;
            use sqlx::Pool as Connection;
            use sqlx as db;
            fn more(_first: Connection<Db>, _second: db::Pool<Db>) {}
            fn load(pool: &Database, other: sqlx::Pool<Db>) { let _ = &state.pool; }
            #[cfg(test)] mod fixture { fn seed(pool: &DbPool) { sqlx::query("SELECT 1"); } }
        };
        let name = "iptv/stream.rs";
        let count = check(name, &file).unwrap();
        assert_eq!(count, 5);
        let mut current = DebtCounts::default();
        current.raw_transport_pool.insert(name.to_owned(), count);
        let empty = DebtCounts::default();
        assert_eq!(compare_counts(&current, &empty).len(), 1);
        assert_eq!(compare_counts(&empty, &current).len(), 1);
        assert!(compare_counts(&current, &current).is_empty());
    }
}
