//! Blocking client for the parts server (`openecraft-parts-server`) or the EPLAN Data
//! Portal (searching and reading only). The requests come from `openecraft_client`;
//! the transport is a trait so that the tools can be tested against an in-memory server.

use crate::args::Options;
use openecraft_client::{check, decode, decode_found, ehttp, text, Call, Connection, Endpoint, PortalKind};
use openecraft_client::access;
use openecraft_client::credentials::{CredentialStore, SystemCredentialStore};
use openecraft_i18n::tr_fmt;
use openecraft_parts::access::{Policy, Settings};
use openecraft_parts::api::{Compact, Compacted, ImportResult, PartQuery, Registration, ServerInfo, Session, UserUpdate};
use openecraft_parts::portal::{AttachmentKind, Catalog, HistoryEntry, PartsRight, SearchResult, User};
use openecraft_parts::{Manufacturers, Part};

pub trait Transport {
    fn fetch(&self, request: &ehttp::Request) -> ehttp::Result<ehttp::Response>;
}

pub struct Http;

impl Transport for Http {
    fn fetch(&self, request: &ehttp::Request) -> ehttp::Result<ehttp::Response> {
        openecraft_client::pinned::fetch_blocking(request)
    }
}

pub struct Server {
    /// Address and token; for the EPLAN Data Portal its address and personal access token.
    pub endpoint: Endpoint,
    pub kind: PortalKind,
    /// The user named the server (`--server`, `OPENECRAFT_SERVER`, `parts_connect` with
    /// its `url`): only then are changes sent to it.
    pub chosen: bool,
    pub transport: Box<dyn Transport>,
    pub credentials: Box<dyn CredentialStore>,
}

impl Server {
    /// Server from `--server` / `--token`, otherwise from the environment
    /// (`OPENECRAFT_SERVER`, `OPENECRAFT_TOKEN`), otherwise the public parts server
    /// (for reading only, without a token).
    pub fn from_options(o: &Options) -> Server {
        Server::from_settings(o, |k| std::env::var(k).ok())
    }

    /// [`Server::from_options`] with the environment variables of `env`.
    pub fn from_settings(o: &Options, env: impl Fn(&str) -> Option<String>) -> Server {
        let env = |k: &str| env(k).filter(|v| !v.trim().is_empty());
        let url = o.server.clone().filter(|v| !v.trim().is_empty()).or_else(|| env("OPENECRAFT_SERVER"));
        // A token is only sent to a server the user named.
        let token = o.token.clone().or_else(|| env("OPENECRAFT_TOKEN")).filter(|_| url.is_some());
        let endpoint = Endpoint { url: url.clone().unwrap_or(Endpoint::default().url), token: token.unwrap_or_default() };
        Server { endpoint, kind: PortalKind::OpenECraft, chosen: url.is_some(), transport: Box::new(Http), credentials: Box::new(SystemCredentialStore) }
    }

    fn fetch(&self, request: ehttp::Request) -> ehttp::Result<ehttp::Response> {
        self.answer(&request)
    }

    /// The answer of the server; a refusal of Cloudflare Access says how to sign in.
    fn answer(&self, request: &ehttp::Request) -> ehttp::Result<ehttp::Response> {
        let response = self.transport.fetch(request);
        if access::is_challenge(&response) {
            return Err(openecraft_i18n::tr("The parts server is behind Cloudflare Access and refused the request: sign in with parts_sign_in_access. A token of the server itself does not pass Access.").to_string());
        }
        response
    }

    /// The connection with the token given, else the sign-in with Cloudflare Access or
    /// the sign-in saved on this computer.
    pub fn connection(&self) -> Result<Connection, String> {
        let fetch = |r: &ehttp::Request| self.transport.fetch(r);
        Ok(access::connection(self.kind, &self.endpoint.url, &self.endpoint.token, self.credentials.as_ref(), &fetch)?.0)
    }

    /// Signs in to the parts server behind Cloudflare Access in the web browser; `open`
    /// shows the sign-in page. The sign-in is saved for this computer's user.
    pub fn sign_in_access(&self, open: &dyn Fn(&str)) -> Result<(), String> {
        let fetch = |r: &ehttp::Request| self.transport.fetch(r);
        access::sign_in(&self.endpoint.url, self.credentials.as_ref(), &fetch, open, &|| false)
    }

    /// Removes the saved sign-in with Cloudflare Access; `true` if there was one.
    pub fn sign_out_access(&self) -> Result<bool, String> {
        access::forget(&self.endpoint.url, self.credentials.as_ref())
    }

    fn call<T: 'static>(&self, call: Call<T>) -> Result<T, String> {
        call.run(|req| self.answer(req))
    }

    /// The parts server for the functions the EPLAN Data Portal does not offer, with
    /// the sign-in saved on this computer when no token is given.
    fn full(&self) -> Result<Endpoint, String> {
        Ok(self.connection()?.parts_server()?.clone())
    }

    /// Refuses changes unless the user named the server: without one the preset is the
    /// public parts server, and a company's parts file must not go there unasked.
    pub fn writable(&self) -> Result<(), String> {
        self.write().map(|_| ())
    }

    /// Refuses sign-in data (a password or a token) for the preset public parts server:
    /// they are only sent to a server the user named.
    pub fn may_sign_in(&self) -> Result<(), String> {
        if self.kind == PortalKind::OpenECraft && !self.chosen {
            return Err(tr_fmt!(
                "No parts server chosen: sign-in data are only sent to a server named with --server, OPENECRAFT_SERVER or parts_connect --url (nothing was sent to {})",
                self.endpoint.url
            ));
        }
        Ok(())
    }

    /// The parts server for changes ([`Server::writable`]) with the sign-in of
    /// [`Server::connection`]; nothing is asked of the preset server, not even Access.
    fn write(&self) -> Result<Endpoint, String> {
        if self.kind == PortalKind::OpenECraft && !self.chosen {
            return Err(tr_fmt!(
                "No parts server chosen: changes are only sent to a server named with --server, OPENECRAFT_SERVER or parts_connect --url (nothing was sent to {})",
                self.endpoint.url
            ));
        }
        self.full()
    }

    pub fn info(&self) -> Result<ServerInfo, String> {
        self.call(self.connection()?.info())
    }

    /// The part, `None` if the server does not know it.
    pub fn get(&self, number: &str) -> Result<Option<Part>, String> {
        self.call(self.connection()?.part(number))
    }

    pub fn put(&self, part: &Part) -> Result<(), String> {
        check(self.fetch(self.write()?.save(part))).map(|_| ())
    }

    pub fn delete(&self, number: &str) -> Result<(), String> {
        check(self.fetch(self.write()?.delete(number))).map(|_| ())
    }

    /// Uploads the content of a parts file (CSV, JSON, BMEcat, EPLAN XML).
    pub fn import(&self, content: Vec<u8>) -> Result<ImportResult, String> {
        decode(self.fetch(self.write()?.import(content, "text/plain; charset=utf-8")))
    }

    /// All parts as CSV.
    pub fn export(&self) -> Result<String, String> {
        text(self.fetch(self.full()?.export()))
    }

    pub fn search(&self, query: &PartQuery) -> Result<SearchResult, String> {
        self.call(self.connection()?.search(query))
    }

    /// The server versions of local parts (update check); the EPLAN Data Portal finds
    /// them by their portal ids.
    pub fn versions(&self, local: &[Part]) -> Result<Vec<Part>, String> {
        let local = self.kind.update_candidates(local);
        let numbers: Vec<String> = local.iter().map(|p| p.number.clone()).collect();
        let ids: Vec<String> = local.iter().map(|p| p.portal_id.clone()).filter(|id| !id.is_empty()).collect();
        if numbers.is_empty() || (self.kind.read_only() && ids.is_empty()) {
            return Ok(Vec::new());
        }
        Ok(self.call(self.connection()?.find(&numbers, &ids))?.parts)
    }

    pub fn history(&self, number: &str) -> Result<Vec<HistoryEntry>, String> {
        decode(self.fetch(self.full()?.history(number)))
    }

    pub fn history_part(&self, number: &str, revision: u64) -> Result<Option<Part>, String> {
        decode_found(self.fetch(self.full()?.history_part(number, revision)))
    }

    pub fn attach(&self, number: &str, name: &str, kind: Option<AttachmentKind>, data: Vec<u8>) -> Result<Part, String> {
        decode(self.fetch(self.write()?.attach(number, name, kind, data)))
    }

    pub fn detach(&self, number: &str, id: &str) -> Result<Part, String> {
        decode(self.fetch(self.write()?.detach(number, id)))
    }

    pub fn file(&self, id: &str) -> Result<Vec<u8>, String> {
        self.call(self.connection()?.file(id))
    }

    pub fn catalogs(&self) -> Result<Vec<Catalog>, String> {
        decode(self.fetch(self.full()?.catalogs()))
    }

    pub fn save_catalog(&self, catalog: &Catalog) -> Result<Catalog, String> {
        decode(self.fetch(self.write()?.save_catalog(catalog)))
    }

    pub fn delete_catalog(&self, id: &str) -> Result<(), String> {
        check(self.fetch(self.write()?.delete_catalog(id))).map(|_| ())
    }

    /// Signs in and uses the session's token from now on (only on a server the user
    /// named: [`Server::may_sign_in`]).
    pub fn login(&mut self, name: &str, password: &str) -> Result<Session, String> {
        self.may_sign_in()?;
        let session: Session = decode(self.fetch(self.full()?.login(name, password)))?;
        self.endpoint.token = session.token.clone();
        Ok(session)
    }

    /// A library of the server as JSON text; `None` when none was stored yet.
    pub fn library(&self, name: &str) -> Result<Option<String>, String> {
        let v: Option<serde_json::Value> = decode_found(self.fetch(self.full()?.library(name)))?;
        Ok(v.map(|v| v.to_string()))
    }

    pub fn save_library(&self, name: &str, json: &str) -> Result<(), String> {
        check(self.fetch(self.write()?.save_library(name, json))).map(|_| ())
    }

    /// The manufacturers of the server; the built-in ones for the EPLAN Data Portal and a server
    /// of an older version, which have no list.
    pub fn manufacturers(&self) -> Result<Manufacturers, String> {
        if self.kind != PortalKind::OpenECraft {
            return Ok(Manufacturers::default());
        }
        Ok(decode_found(self.fetch(self.full()?.manufacturers()))?.unwrap_or_default())
    }

    pub fn favorites(&self) -> Result<Vec<String>, String> {
        decode(self.fetch(self.full()?.favorites()))
    }

    pub fn set_favorites(&self, numbers: &[String]) -> Result<Vec<String>, String> {
        decode(self.fetch(self.write()?.set_favorites(numbers)))
    }

    pub fn users(&self) -> Result<Vec<User>, String> {
        decode(self.fetch(self.full()?.users()))
    }

    pub fn save_user(&self, name: &str, update: &UserUpdate) -> Result<User, String> {
        decode(self.fetch(self.write()?.save_user(name, update)))
    }

    pub fn delete_user(&self, name: &str) -> Result<(), String> {
        check(self.fetch(self.write()?.delete_user(name))).map(|_| ())
    }

    pub fn access(&self) -> Result<Settings<PartsRight>, String> {
        decode(self.fetch(self.full()?.access()))
    }

    pub fn save_access(&self, policy: &Policy<PartsRight>) -> Result<Settings<PartsRight>, String> {
        decode(self.fetch(self.write()?.save_access(policy)))
    }

    pub fn registration(&self) -> Result<Registration, String> {
        decode(self.fetch(self.full()?.registration()))
    }

    pub fn save_registration(&self, registration: &Registration) -> Result<Registration, String> {
        decode(self.fetch(self.write()?.save_registration(registration)))
    }

    pub fn compact(&self, compact: &Compact) -> Result<Compacted, String> {
        decode(self.fetch(self.write()?.compact(compact)))
    }

    pub fn approve_user(&self, name: &str) -> Result<User, String> {
        decode(self.fetch(self.write()?.approve_user(name)))
    }
}

#[cfg(test)]
mod tests;
