//! Projetos do OwCLI: um nome e uma pasta.
//!
//! A conversa de um projeto roda na pasta dele (`--cd`), então o histórico
//! agrupa as conversas pelo `cwd` — aqui só fica a lista que a pessoa montou.
//! Tirar um projeto da lista nunca toca na pasta: o banco não sabe apagar
//! arquivo, e é de propósito.
//!
//! O `path` é único do jeito que foi gravado; a mesma pasta escrita de outro
//! jeito (caixa, `\\?\`) quem barra é a camada de comandos, que conhece o
//! sistema de arquivos.

use crate::{Store, StoreError};
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS owcli_projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    created_at INTEGER
);
"#;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwcliProjectRow {
    pub id: String,
    pub name: String,
    pub path: String,
    /// Segundos desde a época.
    pub created_at: i64,
}

pub(crate) fn init(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

fn linha(r: &rusqlite::Row<'_>) -> rusqlite::Result<OwcliProjectRow> {
    Ok(OwcliProjectRow {
        id: r.get(0)?,
        name: r.get(1)?,
        path: r.get(2)?,
        created_at: r.get::<_, Option<i64>>(3)?.unwrap_or_default(),
    })
}

impl Store {
    /// Os projetos, por nome (sem diferenciar maiúsculas).
    pub fn list_owcli_projects(&self) -> Result<Vec<OwcliProjectRow>, StoreError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, path, created_at FROM owcli_projects
             ORDER BY name COLLATE NOCASE, path",
        )?;
        let rows = stmt.query_map([], linha)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn owcli_project(&self, id: &str) -> Result<Option<OwcliProjectRow>, StoreError> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, name, path, created_at FROM owcli_projects WHERE id = ?1",
                [id],
                linha,
            )
            .optional()?)
    }

    /// Grava um projeto novo. A mesma pasta duas vezes é erro do banco
    /// (`UNIQUE`), não uma atualização silenciosa.
    pub fn add_owcli_project(&self, id: &str, name: &str, path: &str) -> Result<(), StoreError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO owcli_projects (id, name, path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, name, path, Store::now()],
        )?;
        Ok(())
    }

    /// Para o import da configuração: a pasta que já é de um projeto só
    /// troca de nome; a nova entra com `id`. `true` se entrou uma linha nova.
    pub fn upsert_owcli_project_by_path(
        &self,
        id: &str,
        name: &str,
        path: &str,
    ) -> Result<bool, StoreError> {
        let conn = self.conn();
        let mudou = conn.execute(
            "UPDATE owcli_projects SET name = ?1 WHERE path = ?2",
            params![name, path],
        )?;
        if mudou > 0 {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO owcli_projects (id, name, path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, name, path, Store::now()],
        )?;
        Ok(true)
    }

    /// `false` se o projeto não existe.
    pub fn rename_owcli_project(&self, id: &str, name: &str) -> Result<bool, StoreError> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE owcli_projects SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
        Ok(n > 0)
    }

    /// Tira o projeto da lista. A pasta fica onde está. `false` se ele não
    /// existia.
    pub fn remove_owcli_project(&self, id: &str) -> Result<bool, StoreError> {
        let conn = self.conn();
        let n = conn.execute("DELETE FROM owcli_projects WHERE id = ?1", [id])?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn criar_listar_renomear_e_remover() {
        let s = store();
        assert!(s.list_owcli_projects().unwrap().is_empty());
        s.add_owcli_project("p1", "site", "/home/p/OwCLI/projetos/site")
            .unwrap();
        s.add_owcli_project("p2", "API", "/home/p/api").unwrap();

        let lista = s.list_owcli_projects().unwrap();
        let nomes: Vec<&str> = lista.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(nomes, ["API", "site"], "por nome, sem caixa");
        assert!(lista[0].created_at > 0);

        assert!(s.rename_owcli_project("p1", "Site novo").unwrap());
        assert_eq!(s.owcli_project("p1").unwrap().unwrap().name, "Site novo");
        assert!(!s.rename_owcli_project("nao-existe", "x").unwrap());

        assert!(s.remove_owcli_project("p2").unwrap());
        assert!(!s.remove_owcli_project("p2").unwrap());
        assert!(s.owcli_project("p2").unwrap().is_none());
        assert_eq!(s.list_owcli_projects().unwrap().len(), 1);
    }

    #[test]
    fn a_mesma_pasta_nao_entra_duas_vezes() {
        let s = store();
        s.add_owcli_project("p1", "a", "/x").unwrap();
        assert!(s.add_owcli_project("p2", "b", "/x").is_err());
        assert!(s.add_owcli_project("p1", "c", "/y").is_err(), "id repetido");
        assert_eq!(s.list_owcli_projects().unwrap().len(), 1);
    }

    #[test]
    fn o_import_por_pasta_renomeia_ou_acrescenta() {
        let s = store();
        s.add_owcli_project("p1", "antigo", "/x").unwrap();
        assert!(
            !s.upsert_owcli_project_by_path("novo-id", "novo", "/x")
                .unwrap()
        );
        let p = s.owcli_project("p1").unwrap().unwrap();
        assert_eq!((p.name.as_str(), p.path.as_str()), ("novo", "/x"));
        assert!(s.upsert_owcli_project_by_path("p9", "outro", "/z").unwrap());
        assert_eq!(s.list_owcli_projects().unwrap().len(), 2);
    }
}
