//! Service of the route planner. Without an account it only hands out files; accounts, routes and assistants
//! come on top.

pub mod account;
pub mod accounts;
pub mod admin;
pub mod blockcache;
pub mod brake;
pub mod cleanup;
pub mod config;
pub mod connections;
pub mod countries;
pub mod crypto;
pub mod drawing;
pub mod error;
pub mod export;
pub mod flows;
pub mod invitations;
pub mod links;
pub mod mail;
pub mod mapfiles;
pub mod mcp;
pub mod moving;
pub mod passkeys;
pub mod passwords;
pub mod pictures;
pub mod proxy;
pub mod register;
pub mod routes;
pub mod sessions;
pub mod settings;
pub mod signin;
pub mod sites;
pub mod storage;
pub mod storage_admin;
pub mod traffic;
pub mod web;
