//! MCP over HTTP (JSON-RPC, stateless) for assistants somebody connected. A tool is a request to the same addresses
//! the app uses, with the same checks and the same words; only what an assistant needs in another shape has its own
//! function. Nothing here changes who can sign in, and nothing hands out or takes passwords, passkeys or keys.

use crate::connections::{self, Access, Visitor};
use crate::drawing::{Drawing, distance};
use crate::error::{Error, Result, invalid};
use crate::feedback;
use crate::links::{self, Sender};
use crate::loops::{self, Question, Round};
use crate::planning;
use crate::rides;
use crate::routes;
use crate::sessions::SignedIn;
use crate::tours;
use crate::training;
use crate::web::{self, App, Caller};
use crate::wishes::{self, Wish};
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tower::ServiceExt;

const PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_ANSWER: usize = 16 * 1024 * 1024;

pub fn routes() -> Router<App> {
    Router::new().route("/mcp", post(receive))
}

enum Does {
    /// The request of the app with this method and path; `{id}` comes from the arguments, the rest is the body.
    Ask(Method, &'static str),
    ListRoutes,
    ReadRoute,
    PlanRoute,
    FindRounds,
    WishRounds,
    TakeRound,
    WriteGpx,
    ShareLink,
    SendFeedback,
    ReadRide,
    ReadTour,
    ReadTraining,
    ReadTemplates,
}

struct Tool {
    name: &'static str,
    needs: Access,
    does: Does,
    /// The person has to be asked first.
    is_grave: bool,
    description: &'static str,
    /// Properties of the arguments as JSON schema; all are required unless marked with "optional".
    arguments: fn() -> Value,
}

fn nothing() -> Value {
    json!({})
}
fn id() -> Value {
    json!({"id": {"type": "integer"}})
}
fn ids() -> Value {
    json!({"ids": {"type": "array", "items": {"type": "integer"}, "minItems": 1}})
}
fn name() -> Value {
    json!({"name": {"type": "string"}})
}
fn id_and_name() -> Value {
    json!({"id": {"type": "integer"}, "name": {"type": "string"}})
}

/// What a workout consists of; `all` of it has to be there for a new one.
fn workout(all: bool) -> Value {
    let step = json!({
        "type": "object",
        "properties": {
            "name": {"type": "string", "maxLength": 60, "description": "What to do, like Einfahren"},
            "seconds": {"type": "integer", "minimum": 1},
            "zone": {"type": "integer", "minimum": 1, "maximum": 5,
                "description": "1 very easy, 2 easy (can talk), 3 moderate, 4 fast, 5 hard"},
        },
        "required": ["seconds", "zone"],
    });
    let repeated = json!({
        "type": "object",
        "description": "These steps one after the other, so many times",
        "properties": {
            "times": {"type": "integer", "minimum": 2, "maximum": 50},
            "steps": {"type": "array", "items": step, "minItems": 1, "maxItems": 10},
        },
        "required": ["times", "steps"],
    });
    let mut a = json!({
        "name": {"type": "string", "maxLength": 100},
        "notes": {"type": "string", "maxLength": 2000, "optional": true},
        "steps": {"type": "array", "items": {"anyOf": [step, repeated]}, "maxItems": 50, "optional": true},
        "route_id": {"type": ["integer", "null"], "optional": true},
    });
    if !all {
        a["name"]["optional"] = json!(true);
    }
    a
}
fn day() -> Value {
    json!({"type": "string", "format": "date"})
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "account_read",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/me"),
        is_grave: false,
        description: "Whose account this is.",
        arguments: nothing,
    },
    Tool {
        name: "routes_list",
        needs: Access::Read,
        does: Does::ListRoutes,
        is_grave: false,
        description: "The saved bike routes, newest first, and the folders. Lengths and climbing in metres, riding time \
            without breaks in minutes, metres by surface (rough: cobbles and bad roads), towns along the way. text searches \
            names and towns.",
        arguments: || {
            json!({
                "text": {"type": "string", "optional": true},
                "folder_id": {"type": "integer", "optional": true},
            })
        },
    },
    Tool {
        name: "route_read",
        needs: Access::Read,
        does: Does::ReadRoute,
        is_grave: false,
        description: "One route in detail: also metres on big roads, metres on steps, lowest and highest place, the points it was \
            planned with and its course with few points, both as [lon, lat].",
        arguments: id,
    },
    Tool {
        name: "route_gpx",
        needs: Access::Read,
        does: Does::WriteGpx,
        is_grave: false,
        description: "The whole route as a GPX file, as text. Long: only if the exact course is needed.",
        arguments: id,
    },
    Tool {
        name: "route_link",
        needs: Access::Write,
        does: Does::ShareLink,
        is_grave: false,
        description: "A link to the GPX file of a route, for a bike computer or a friend. Whoever has the link can open it for 30 \
            days; the route shows where it starts.",
        arguments: id,
    },
    Tool {
        name: "route_plan",
        needs: Access::Write,
        does: Does::PlanRoute,
        is_grave: false,
        description: "Plan a bike route on real roads through 2 to 50 points in this order, and save it. bike: road (asphalt) or \
            gravel. closed leads back to the start. Name the towns at the points. Look at the answer (length, climbing, \
            surfaces) and plan again with other points if it does not fit; delete what is not wanted.",
        arguments: || {
            json!({
                "name": {"type": "string"},
                "bike": {"type": "string", "enum": ["road", "gravel"]},
                "points": {"type": "array", "minItems": 2, "maxItems": 50, "items": {
                    "type": "object",
                    "properties": {"lon": {"type": "number"}, "lat": {"type": "number"}, "name": {"type": "string"}},
                    "required": ["lon", "lat"],
                }},
                "closed": {"type": "boolean", "optional": true},
                "avoid_big_roads": {"type": "boolean", "default": true, "optional": true},
                "folder_id": {"type": "integer", "optional": true},
            })
        },
    },
    Tool {
        name: "rounds_find",
        needs: Access::Read,
        does: Does::FindRounds,
        is_grave: false,
        description: "Find up to 3 rounds from a start ([lon, lat]) that fit a riding time (minutes, without breaks) or a \
            length (km), optionally past a place to stop: cafe, ice or water. Every round has passed a check: rideable with \
            this bike, little of it ridden twice. Figures: metres, minutes, steepest 100 m in percent, metres by surface. \
            stop.opening_hours is as entered in OpenStreetMap; null means unknown, say so; stop.closed_now means its months \
            leave out this one, say so too. passes may be closed in winter. \
            For more distance ask again with a larger km and the bearing of the round. This does not use the built-in AI. \
            Show the rounds to the person; save the one they pick with rounds_take.",
        arguments: || {
            json!({
                "start": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "bike": {"type": "string", "enum": ["road", "gravel"]},
                "minutes": {"type": "integer", "optional": true},
                "km": {"type": "number", "optional": true},
                "stop": {"type": "string", "enum": ["cafe", "ice", "water"], "optional": true},
                "via": {"type": "array", "items": {"type": "string"}, "maxItems": 3, "optional": true},
                "bearing": {"type": "number", "optional": true},
                "avoid_big_roads": {"type": "boolean", "default": true, "optional": true},
            })
        },
    },
    Tool {
        name: "rounds_wish",
        needs: Access::Write,
        does: Does::WishRounds,
        is_grave: false,
        description: "The same search from a wish in words, read by the built-in AI of this server. Each call counts against \
            the person's wishes per month, the same count as in the app. Prefer rounds_find, which costs nothing: you can \
            read the wish yourself.",
        arguments: || {
            json!({
                "text": {"type": "string"},
                "start": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "bike": {"type": "string", "enum": ["road", "gravel"]},
                "avoid_big_roads": {"type": "boolean", "default": true, "optional": true},
            })
        },
    },
    Tool {
        name: "rounds_take",
        needs: Access::Write,
        does: Does::TakeRound,
        is_grave: true,
        description: "Save a proposed round as a route, exactly as it was shown. id comes from rounds_find or rounds_wish \
            and holds for a day. Only after the person picked it.",
        arguments: id,
    },
    Tool {
        name: "route_change",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/routes/{id}"),
        is_grave: false,
        description: "Give a route another name.",
        arguments: id_and_name,
    },
    Tool {
        name: "routes_file",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/routes"),
        is_grave: false,
        description: "Put routes into a folder, or out of their folder with folder_id null.",
        arguments: || {
            let mut a = ids();
            a["folder_id"] = json!({"type": ["integer", "null"]});
            a
        },
    },
    Tool {
        name: "routes_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/routes"),
        is_grave: true,
        description: "Delete routes for good.",
        arguments: ids,
    },
    Tool {
        name: "folder_create",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/folders"),
        is_grave: false,
        description: "Make a folder.",
        arguments: name,
    },
    Tool {
        name: "folder_change",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/folders/{id}"),
        is_grave: false,
        description: "Give a folder another name.",
        arguments: id_and_name,
    },
    Tool {
        name: "folder_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/folders/{id}"),
        is_grave: true,
        description: "Delete a folder. The routes inside stay, without a folder.",
        arguments: id,
    },
    Tool {
        name: "route_share",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/routes/{id}/share"),
        is_grave: true,
        description: "A link for planning this route together. Whoever has it and an account here sees the whole route, \
            with its start, and may change it, until route_unshare.",
        arguments: id,
    },
    Tool {
        name: "route_unshare",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/routes/{id}/share"),
        is_grave: true,
        description: "End planning together: the link stops working and nobody else gets to the route any more.",
        arguments: id,
    },
    Tool {
        name: "rides_list",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/rides"),
        is_grave: false,
        description: "The rides the person arranged: name, day and time, how many come.",
        arguments: nothing,
    },
    Tool {
        name: "ride_read",
        needs: Access::Read,
        does: Does::ReadRide,
        is_grave: false,
        description: "One ride: lengths and times, and who joins where and when. Where anybody lives is not known here.",
        arguments: id,
    },
    Tool {
        name: "ride_create",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/rides"),
        is_grave: true,
        description: "Arrange a ride along a saved route and get the link for the others; they need no account. starts_at \
            like 2027-01-03T09:00, local time. short_route_id: a shorter route with the same end, both arrive together. \
            hide_ends (default true) leaves out the first and last 500 m.",
        arguments: || {
            json!({
                "name": {"type": "string"},
                "starts_at": {"type": "string"},
                "route_id": {"type": "integer"},
                "short_route_id": {"type": "integer", "optional": true},
                "hide_ends": {"type": "boolean", "default": true, "optional": true},
            })
        },
    },
    Tool {
        name: "ride_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/rides/{id}"),
        is_grave: true,
        description: "Call a ride off; its link stops working.",
        arguments: id,
    },
    Tool {
        name: "groups_list",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/groups"),
        is_grave: false,
        description: "Groups: the person's own with their role and how much waits for an answer, and the others they could join.",
        arguments: nothing,
    },
    Tool {
        name: "group_read",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/groups/{id}"),
        is_grave: false,
        description: "One group. For members: who is in it, folders and tours (proposed, approved, returned with a reason); \
            for leaders also who asks to join. Others see only name, description and size.",
        arguments: id,
    },
    Tool {
        name: "tours_list",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/tours"),
        is_grave: false,
        description: "The tours of all groups the person is in, with group, meeting point, state and figures.",
        arguments: nothing,
    },
    Tool {
        name: "group_create",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups"),
        is_grave: true,
        description: "Make a group; the person leads it. join: open (anybody at once), request (a leader agrees) or invite \
            (only through the link).",
        arguments: || {
            json!({
                "name": {"type": "string"},
                "description": {"type": "string", "optional": true},
                "join": {"type": "string", "enum": ["open", "request", "invite"]},
            })
        },
    },
    Tool {
        name: "group_change",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/groups/{id}"),
        is_grave: true,
        description: "Change name, description or the way in of a group. Leaders only.",
        arguments: || {
            json!({
                "id": {"type": "integer"},
                "name": {"type": "string", "optional": true},
                "description": {"type": "string", "optional": true},
                "join": {"type": "string", "enum": ["open", "request", "invite"], "optional": true},
            })
        },
    },
    Tool {
        name: "ai_usage",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/ai"),
        is_grave: false,
        description: "Wishes to the built-in AI and what they cost, by month, and the limit per account.",
        arguments: nothing,
    },
    Tool {
        name: "training_read",
        needs: Access::Read,
        does: Does::ReadTraining,
        is_grave: false,
        description: "The training calendar between two days (like 2027-01-04, at most 100 days): workouts with their steps, \
            minutes, load (minutes times zone) and route. A workout without steps takes as long as its route.",
        arguments: || json!({"from": day(), "to": day()}),
    },
    Tool {
        name: "training_templates",
        needs: Access::Read,
        does: Does::ReadTemplates,
        is_grave: false,
        description: "The person's own workout templates, and starters everybody has. Plan an own one with workout_copy, a \
            starter by handing its content to workout_create.",
        arguments: nothing,
    },
    Tool {
        name: "workout_create",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/training/workouts"),
        is_grave: false,
        description: "Plan a workout on a day, or with day null keep it as a template. Needs steps, a route, or both.",
        arguments: || {
            let mut a = workout(true);
            a["day"] = json!({"type": ["string", "null"], "format": "date"});
            a
        },
    },
    Tool {
        name: "workout_change",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/training/workouts/{id}"),
        is_grave: false,
        description: "Move a workout to another day, or change its content. Only what is given changes; steps are replaced as \
            a whole. version as training_read gave it, needed for everything but the day.",
        arguments: || {
            let mut a = workout(false);
            a["id"] = json!({"type": "integer"});
            a["day"] = json!({"type": "string", "format": "date", "optional": true});
            a["version"] = json!({"type": "integer", "optional": true});
            a
        },
    },
    Tool {
        name: "workout_copy",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/training/workouts/{id}/copy"),
        is_grave: false,
        description: "The same workout, or a template, on further days; template true also keeps it as a template.",
        arguments: || {
            json!({
                "id": {"type": "integer"},
                "days": {"type": "array", "items": day(), "maxItems": 60, "optional": true},
                "template": {"type": "boolean", "default": false, "optional": true},
            })
        },
    },
    Tool {
        name: "group_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/groups/{id}"),
        is_grave: true,
        description: "Delete a group with its folders and tours, for everybody. Leaders only.",
        arguments: id,
    },
    Tool {
        name: "group_join",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/join"),
        is_grave: true,
        description: "Join a group, or ask to. Its members then see the person's name.",
        arguments: id,
    },
    Tool {
        name: "group_leave",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/leave"),
        is_grave: true,
        description: "Leave a group or take back a request; open proposals there are deleted. The only leader cannot leave.",
        arguments: id,
    },
    Tool {
        name: "group_answer",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/requests/{user}"),
        is_grave: true,
        description: "Accept or turn down somebody who asks to join. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "user": {"type": "integer"}, "accept": {"type": "boolean"}}),
    },
    Tool {
        name: "group_role",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/groups/{id}/members/{user}"),
        is_grave: true,
        description: "Make a member a leader, or a leader a member. Leaders only.",
        arguments: || {
            json!({"id": {"type": "integer"}, "user": {"type": "integer"},
                "role": {"type": "string", "enum": ["leader", "member"]}})
        },
    },
    Tool {
        name: "group_remove",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/groups/{id}/members/{user}"),
        is_grave: true,
        description: "Remove somebody from a group. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "user": {"type": "integer"}}),
    },
    Tool {
        name: "group_link",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/link"),
        is_grave: true,
        description: "The invitation link of a group. Whoever has it and an account here gets in. Leaders only.",
        arguments: id,
    },
    Tool {
        name: "group_link_end",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/groups/{id}/link"),
        is_grave: true,
        description: "End the invitation link of a group. Leaders only.",
        arguments: id,
    },
    Tool {
        name: "group_folder_create",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/folders"),
        is_grave: false,
        description: "Make a folder for the tours of a group. Leaders only.",
        arguments: id_and_name,
    },
    Tool {
        name: "group_folder_change",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/groups/{id}/folders/{folder}"),
        is_grave: false,
        description: "Give a folder of a group another name. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "folder": {"type": "integer"}, "name": {"type": "string"}}),
    },
    Tool {
        name: "group_folder_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/groups/{id}/folders/{folder}"),
        is_grave: true,
        description: "Delete a folder of a group; its tours stay. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "folder": {"type": "integer"}}),
    },
    Tool {
        name: "tour_propose",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/groups/{id}/tours"),
        is_grave: true,
        description: "Propose one of the person's routes to a group (id) from a meeting point on. The group gets a copy \
            starting there, without the surroundings of where the route starts and ends; leaders approve it. Say where \
            the meeting point is with at [lon, lat] beside the route, or at_m metres along it, and name it in \
            meeting_point (a public place, never somebody's home). name: never mention where the route starts. replaces: an \
            own tour of this group that this is a new version of; an approved one counts until a leader approves the new one.",
        arguments: || {
            json!({
                "id": {"type": "integer"},
                "route_id": {"type": "integer"},
                "name": {"type": "string"},
                "meeting_point": {"type": "string"},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "optional": true},
                "at_m": {"type": "integer", "optional": true},
                "replaces": {"type": "integer", "optional": true},
            })
        },
    },
    Tool {
        name: "tour_read",
        needs: Access::Read,
        does: Does::ReadTour,
        is_grave: false,
        description: "One tour of a group: figures, meeting point, state and reason.",
        arguments: id,
    },
    Tool {
        name: "tour_approve",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/tours/{id}/approve"),
        is_grave: true,
        description: "Approve a proposed tour: then everybody in the group sees it. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "folder_id": {"type": "integer", "optional": true}}),
    },
    Tool {
        name: "tour_return",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/tours/{id}/return"),
        is_grave: true,
        description: "Give a proposed tour back with a reason for the proposer. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "reason": {"type": "string"}}),
    },
    Tool {
        name: "tour_file",
        needs: Access::Write,
        does: Does::Ask(Method::PATCH, "/tours/{id}"),
        is_grave: false,
        description: "Put a tour into a folder of its group, or out with folder_id null. Leaders only.",
        arguments: || json!({"id": {"type": "integer"}, "folder_id": {"type": ["integer", "null"]}}),
    },
    Tool {
        name: "tour_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/tours/{id}"),
        is_grave: true,
        description: "Delete a tour from its group. The proposer may take back their own, leaders any.",
        arguments: id,
    },
    Tool {
        name: "week_copy",
        needs: Access::Write,
        does: Does::Ask(Method::POST, "/training/weeks/copy"),
        is_grave: false,
        description: "All workouts of the seven days from \"from\" on once more, from \"to\" on. Weeks start on Monday. What \
            is planned there already stays.",
        arguments: || json!({"from": day(), "to": day()}),
    },
    Tool {
        name: "workouts_delete",
        needs: Access::Write,
        does: Does::Ask(Method::DELETE, "/training/workouts"),
        is_grave: true,
        description: "Delete workouts or templates for good.",
        arguments: ids,
    },
    Tool {
        name: "feedback_send",
        needs: Access::Write,
        does: Does::SendFeedback,
        is_grave: true,
        description: "Send feedback about the route planner to whoever runs the server; it becomes a card on their task board. \
            Goes along: the message, the person's name, \"KI-Programm\" and the version. Nothing else: put no places, routes \
            or training data into the message unless the person wants that.",
        arguments: || json!({"message": {"type": "string", "maxLength": 4000}}),
    },
    Tool {
        name: "operator_read",
        needs: Access::Read,
        does: Does::Ask(Method::GET, "/operator"),
        is_grave: false,
        description: "Who runs this server, whom data goes to and how long it is kept, as people read it in the app. missing: \
            entries nobody has filled in yet. Only an admin changes them, in the app.",
        arguments: nothing,
    },
    Tool {
        name: "server_overview",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/overview"),
        is_grave: false,
        description: "Numbers of the server: accounts, saved routes, traffic and storage by month, size of maps and database, version, \
            and what the page about the operator still lacks (operator_missing).",
        arguments: nothing,
    },
    Tool {
        name: "users_list",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/users"),
        is_grave: false,
        description: "Everybody with an account. Their routes are private and not visible to admins.",
        arguments: nothing,
    },
    Tool {
        name: "invitations_list",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/invitations"),
        is_grave: false,
        description: "Invitations nobody has used yet.",
        arguments: nothing,
    },
    Tool {
        name: "invite",
        needs: Access::Admin,
        does: Does::Ask(Method::POST, "/admin/invitations"),
        is_grave: true,
        description: "Invite somebody. With an email and a mail server the link is mailed, otherwise it is returned once: \
            whoever has it can make an account within 14 days.",
        arguments: || json!({"email": {"type": "string", "optional": true}}),
    },
    Tool {
        name: "invitation_take_back",
        needs: Access::Admin,
        does: Does::Ask(Method::DELETE, "/admin/invitations/{id}"),
        is_grave: true,
        description: "Take back an invitation; its link stops working.",
        arguments: id,
    },
    Tool {
        name: "registration_read",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/settings"),
        is_grave: false,
        description: "Whether only invited people can make an account (invite) or everybody (open).",
        arguments: nothing,
    },
    Tool {
        name: "storage_status",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/storage"),
        is_grave: false,
        description: "Where map files and pictures are kept (this server or S3) and how far a move is.",
        arguments: nothing,
    },
    Tool {
        name: "address_status",
        needs: Access::Admin,
        does: Does::Ask(Method::GET, "/admin/address"),
        is_grave: false,
        description: "The address of the server, and during a move who still signs in at the old one.",
        arguments: nothing,
    },
    Tool {
        name: "address_remind",
        needs: Access::Admin,
        does: Does::Ask(Method::POST, "/admin/address/remind"),
        is_grave: true,
        description: "Mail everybody who still signs in at the old address that they should move.",
        arguments: nothing,
    },
];

fn described(tool: &Tool) -> Value {
    let mut properties = (tool.arguments)();
    let mut required = Vec::new();
    for (name, p) in properties.as_object_mut().into_iter().flatten() {
        if p.as_object_mut()
            .is_some_and(|p| p.remove("optional").is_none())
        {
            required.push(name.clone());
        }
    }
    if tool.is_grave {
        properties["confirm"] =
            json!({"type": "boolean", "description": "true only after the person agreed"});
        required.push("confirm".into());
    }
    let is_read = matches!(
        tool.does,
        Does::Ask(Method::GET, _)
            | Does::ListRoutes
            | Does::ReadRoute
            | Does::ReadRide
            | Does::ReadTour
            | Does::ReadTraining
            | Does::ReadTemplates
            | Does::WriteGpx
            | Does::FindRounds
    );
    json!({
        "name": tool.name,
        "description": tool.description,
        "inputSchema": {"type": "object", "properties": properties, "required": required},
        "annotations": {"readOnlyHint": is_read, "destructiveHint": tool.is_grave, "openWorldHint": false},
    })
}

async fn receive(
    State(app): State<App>,
    caller: Caller,
    headers: HeaderMap,
    body: String,
) -> Result<Response> {
    let origin = &caller.site.origin;
    if headers
        .get(header::ORIGIN)
        .is_some_and(|o| o != origin.as_str())
    {
        return Err(Error::Forbidden(
            "Diese Anfrage kam von einer fremden Seite.",
        ));
    }
    let key = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let visitor = match key {
        Some(key) => connections::by_key(&app.db, key).await?,
        None => None,
    };
    let Some(visitor) = visitor else {
        let hint = format!(
            "Bearer resource_metadata=\"{origin}/.well-known/oauth-protected-resource/mcp\""
        );
        return Ok((
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, hint)],
            Json(json!({"error": "invalid_token"})),
        )
            .into_response());
    };
    let failure = |code: i32, text: &str| {
        let e = json!({"jsonrpc": "2.0", "id": null, "error": {"code": code, "message": text}});
        (StatusCode::BAD_REQUEST, Json(e)).into_response()
    };
    let Ok(message) = serde_json::from_str::<Value>(&body) else {
        return Ok(failure(-32700, "not JSON"));
    };
    if !message.is_object() {
        return Ok(failure(-32600, "one message at a time"));
    }
    let Some(id) = message.get("id") else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = PROTOCOLS
                .into_iter()
                .find(|p| *p == asked)
                .unwrap_or(PROTOCOLS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "route-planner", "title": "Routenplaner", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Bike routes and planned training of one person. Answer in their language; metres become kilometres, minutes hours.",
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tools: Vec<Value> = TOOLS
                .iter()
                .filter(|t| t.needs <= visitor.access)
                .map(described)
                .collect();
            Ok(json!({"tools": tools}))
        }
        "tools/call" => {
            let tool = params["name"].as_str().unwrap_or_default();
            let (text, is_error) =
                match call(&app, &caller, visitor, tool, &params["arguments"]).await {
                    Ok(Value::String(text)) => (text, false),
                    Ok(v) => (v.to_string(), false),
                    Err(e) => {
                        if let Error::Internal(cause) = &e {
                            tracing::error!("{tool}: {cause}");
                        }
                        (e.message().into_owned(), true)
                    }
                };
            Ok(json!({"content": [{"type": "text", "text": text}], "isError": is_error}))
        }
        _ => Err(json!({"code": -32601, "message": "method not found"})),
    };
    let mut answer = json!({"jsonrpc": "2.0", "id": id});
    match result {
        Ok(r) => answer["result"] = r,
        Err(e) => answer["error"] = e,
    }
    Ok(Json(answer).into_response())
}

/// The numbers in a path come from the arguments of the same name.
fn filled(path: &str, arguments: &Value) -> Result<String> {
    let mut path = path.to_owned();
    for name in ["id", "user", "folder"] {
        let place = format!("{{{name}}}");
        if path.contains(&place) {
            let number = arguments[name].as_u64().ok_or_else(|| {
                Error::Invalid(format!("{name} fehlt oder ist keine Nummer.").into())
            })?;
            path = path.replace(&place, &number.to_string());
        }
    }
    Ok(path)
}

fn route_id(arguments: &Value) -> Result<u64> {
    arguments["id"]
        .as_u64()
        .ok_or_else(|| Error::Invalid("id fehlt oder ist keine Nummer.".into()))
}

async fn call(
    app: &App,
    caller: &Caller,
    visitor: Visitor,
    name: &str,
    arguments: &Value,
) -> Result<Value> {
    let Some(tool) = TOOLS
        .iter()
        .find(|t| t.name == name && t.needs <= visitor.access)
    else {
        return Err(Error::Forbidden(
            "Das ist dieser Verbindung nicht erlaubt. Was sie darf, legt die Person beim Verbinden fest.",
        ));
    };
    if tool.is_grave && arguments["confirm"] != true {
        return invalid("Frage zuerst die Person und wiederhole es dann mit confirm: true.");
    }
    let user_id = visitor.user.id;
    match &tool.does {
        Does::Ask(method, path) => {
            let path = filled(path, arguments)?;
            let mut answer = ask(
                app,
                caller,
                visitor,
                tool.is_grave,
                method.clone(),
                &path,
                arguments,
            )
            .await?;
            // No flood of coordinates.
            if let Some(tours) = answer.get_mut("tours").and_then(Value::as_array_mut) {
                for tour in tours.iter_mut().filter_map(Value::as_object_mut) {
                    tour.remove("outline");
                }
            }
            Ok(answer)
        }
        Does::ListRoutes => list_routes(app, user_id, arguments).await,
        Does::ReadRoute => read_route(app, user_id, route_id(arguments)?).await,
        Does::ReadRide => {
            let mut ride =
                rides::read(app, &caller.site.origin, user_id, route_id(arguments)?).await?;
            // Whoever has the link can join: that is more than looking.
            if visitor.access < Access::Write
                && let Some(ride) = ride.as_object_mut()
            {
                ride.remove("link");
            }
            // No flood of coordinates.
            for length in ["long", "short"] {
                if let Some(way) = ride["ride"][length].as_object_mut() {
                    way.remove("course");
                }
            }
            Ok(ride)
        }
        Does::ReadTour => {
            let mut tour = tours::full(&app.db, user_id, route_id(arguments)?).await?;
            // No flood of coordinates.
            if let Some(tour) = tour.as_object_mut() {
                tour.remove("course");
                tour.remove("outline");
            }
            Ok(tour)
        }
        Does::ReadTraining => {
            let text = |name: &str| arguments[name].as_str().unwrap_or_default();
            let workouts = training::plan(&app.db, user_id, text("from"), text("to")).await?;
            Ok(training::without_pictures(json!({"workouts": workouts})))
        }
        Does::ReadTemplates => Ok(training::without_pictures(
            training::templates(&app.db, user_id).await?,
        )),
        Does::PlanRoute => {
            let id = planning::plan(app, user_id, arguments).await?;
            read_route(app, user_id, id).await
        }
        Does::FindRounds => {
            let Ok(question) = serde_json::from_value::<Question>(arguments.clone()) else {
                return invalid(
                    "Es fehlt etwas: start [lon, lat], bike (road oder gravel) und minutes oder km.",
                );
            };
            let rounds = loops::find(app, user_id, &question).await?;
            Ok(json!({"rounds": propose(app, user_id, rounds).await?}))
        }
        Does::WishRounds => {
            let Ok(wish) = serde_json::from_value::<Wish>(arguments.clone()) else {
                return invalid(
                    "Es fehlt etwas: text, start [lon, lat] und bike (road oder gravel).",
                );
            };
            let answer = wishes::wish(app, user_id, true, wish).await?;
            Ok(json!({
                "understood": answer.question.shown(),
                "rounds": propose(app, user_id, answer.rounds).await?,
                "wishes": answer.usage,
            }))
        }
        Does::TakeRound => {
            let id = take(app, user_id, route_id(arguments)?).await?;
            read_route(app, user_id, id).await
        }
        Does::WriteGpx => {
            let (_, drawing) = routes::read(&app.db, user_id, route_id(arguments)?).await?;
            Ok(Value::String(
                String::from_utf8_lossy(&drawing.gpx()?).into_owned(),
            ))
        }
        Does::SendFeedback => {
            let message = arguments["message"].as_str().unwrap_or_default();
            feedback::from_assistant(app, &visitor.user, message).await
        }
        Does::ShareLink => {
            let (_, drawing) = routes::read_own(&app.db, user_id, route_id(arguments)?).await?;
            let shared = links::create(&app.db, Sender::Account(user_id), &drawing.gpx()?).await?;
            Ok(json!({
                "url": format!("{}/l/{}.gpx", caller.site.origin, shared.token),
                "expires_at": shared.expires_at,
            }))
        }
    }
}

/// Asks this very service like the app would, as the person the assistant acts for.
async fn ask(
    app: &App,
    caller: &Caller,
    visitor: Visitor,
    is_confirmed: bool,
    method: Method,
    path: &str,
    arguments: &Value,
) -> Result<Value> {
    let failed = |e: &dyn std::fmt::Display| Error::Internal(format!("tool: {e}"));
    let body = if arguments.is_object() {
        arguments.clone()
    } else {
        json!({})
    };
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(Caller {
            session: None,
            ..caller.clone()
        })
        .extension(SignedIn::through_assistant(visitor.user, is_confirmed))
        .body(Body::from(body.to_string()))
        .map_err(|e| failed(&e))?;
    let response = web::api(app.clone())
        .with_state(app.clone())
        .oneshot(request)
        .await
        .map_err(|e| failed(&e))?;
    let is_success = response.status().is_success();
    let bytes = axum::body::to_bytes(response.into_body(), MAX_ANSWER)
        .await
        .map_err(|e| failed(&e))?;
    let answer: Value = serde_json::from_slice(&bytes)?;
    if is_success {
        Ok(answer)
    } else {
        let text = answer["error"]
            .as_str()
            .unwrap_or("Das hat nicht geklappt.");
        invalid(text.to_owned())
    }
}

/// Proposals kept per person; older ones make room.
const PROPOSALS: u32 = 12;

/// Keeps the rounds for `rounds_take` and describes them without their course: a list is for choosing.
async fn propose(app: &App, user_id: u64, rounds: Vec<Round>) -> Result<Vec<Value>> {
    let mut shown = Vec::new();
    for round in rounds {
        let id = sqlx::query(
            "INSERT INTO loop_proposals (user_id, made_at, climb_m, drawing) VALUES (?, UTC_TIMESTAMP(), ?, ?)",
        )
        .bind(user_id)
        .bind(round.climb_m)
        .bind(round.drawing().pack()?)
        .execute(&app.db)
        .await?
        .last_insert_id();
        let mut v = serde_json::to_value(&round)?;
        if let Some(v) = v.as_object_mut() {
            v.remove("plan");
            v.remove("lines");
            v.insert("id".into(), json!(id));
            v.insert("name".into(), json!(round.plan.name));
        }
        shown.push(v);
    }
    sqlx::query(
        "DELETE FROM loop_proposals WHERE user_id = ? AND id <= COALESCE((SELECT id FROM \
         (SELECT id FROM loop_proposals WHERE user_id = ? ORDER BY id DESC LIMIT 1 OFFSET ?) AS old), 0)",
    )
    .bind(user_id)
    .bind(user_id)
    .bind(PROPOSALS)
    .execute(&app.db)
    .await?;
    Ok(shown)
}

/// Saves one of the person's own proposals.
async fn take(app: &App, user_id: u64, id: u64) -> Result<u64> {
    let found: Option<(Option<u32>, Vec<u8>)> = sqlx::query_as(
        "SELECT climb_m, drawing FROM loop_proposals WHERE id = ? AND user_id = ? \
         AND made_at > UTC_TIMESTAMP() - INTERVAL 1 DAY",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&app.db)
    .await?;
    let (climb_m, packed) = found.ok_or(Error::NotFound)?;
    let drawing = Drawing::unpack(&packed)?;
    let save = routes::Save {
        plan: drawing.plan,
        lines: drawing.lines,
        climb_m,
        places: Vec::new(),
        folder_id: None,
        version: None,
    };
    routes::create(app, user_id, save).await
}

/// Without the course: a list is for choosing.
async fn list_routes(app: &App, user_id: u64, arguments: &Value) -> Result<Value> {
    let text = arguments["text"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let folder = arguments["folder_id"].as_u64();
    let found: Vec<Value> = routes::list(&app.db, user_id)
        .await?
        .into_iter()
        .filter(|r| folder.is_none() || r.folder_id == folder)
        .filter(|r| {
            std::iter::once(&r.name)
                .chain(&r.places)
                .any(|t| t.to_lowercase().contains(&text))
        })
        .map(|r| {
            let mut v = serde_json::to_value(r)?;
            for field in ["outline", "picture", "version"] {
                v.as_object_mut().and_then(|v| v.remove(field));
            }
            Ok(v)
        })
        .collect::<Result<_>>()?;
    Ok(json!({"routes": found, "folders": routes::folders(&app.db, user_id).await?}))
}

async fn read_route(app: &App, user_id: u64, id: u64) -> Result<Value> {
    let (summary, drawing) = routes::read(&app.db, user_id, id).await?;
    let (mut big_road, mut steps) = (0.0, 0.0);
    let mut heights = Vec::new();
    for (_, line) in &drawing.lines {
        heights.extend(line.coordinates.iter().filter_map(|c| c.2));
        for (i, section) in line.sections.iter().enumerate() {
            let end = line
                .sections
                .get(i + 1)
                .map_or(line.coordinates.len() - 1, |s| s.start);
            let metres: f64 = line.coordinates[section.start..=end]
                .windows(2)
                .map(|w| distance((w[0].0, w[0].1), (w[1].0, w[1].1)))
                .sum();
            if section.big_road {
                big_road += metres;
            }
            if section.steps {
                steps += metres;
            }
        }
    }
    let mut v = serde_json::to_value(summary)?;
    v.as_object_mut().and_then(|v| v.remove("picture"));
    v["big_road_m"] = json!(big_road.round() as u32);
    v["steps_m"] = json!(steps.round() as u32);
    v["lowest_m"] = json!(heights.iter().copied().reduce(f64::min));
    v["highest_m"] = json!(heights.iter().copied().reduce(f64::max));
    v["points"] = json!(drawing.plan.points.iter().map(|p| p.at).collect::<Vec<_>>());
    // Cafés, ice and water the route was planned past.
    v["stops"] = json!(
        drawing
            .plan
            .points
            .iter()
            .filter_map(|p| p
                .stop
                .as_ref()
                .map(|s| json!({"at": p.at, "name": s.name, "opening_hours": s.opening_hours})))
            .collect::<Vec<_>>()
    );
    Ok(v)
}
