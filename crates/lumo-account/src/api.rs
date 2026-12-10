use serde::de::DeserializeOwned;

use crate::error::{Error, Result};
use crate::transport::{Request, Transport};
use crate::wire::{
    AddressesResponse, ConversationResponse, EventsResponse, LatestEventResponse,
    MasterKeysResponse, SpaceResponse, SpacesResponse, UserResponse,
};

async fn get_json<T: Transport, R: DeserializeOwned>(transport: &T, request: Request) -> Result<R> {
    let path = request.path.clone();
    let response = transport.send(request).await?;
    if !(200..300).contains(&response.status) {
        return Err(Error::Status {
            path,
            status: response.status,
        });
    }
    serde_json::from_slice(&response.body).map_err(|source| Error::Decode { path, source })
}

pub async fn user<T: Transport>(transport: &T) -> Result<UserResponse> {
    get_json(transport, Request::get("core/v4/users")).await
}

pub async fn addresses<T: Transport>(transport: &T) -> Result<AddressesResponse> {
    get_json(transport, Request::get("core/v4/addresses")).await
}

pub async fn master_keys<T: Transport>(transport: &T) -> Result<MasterKeysResponse> {
    get_json(transport, Request::get("lumo/v1/masterkeys")).await
}

pub async fn post_master_key<T: Transport>(transport: &T, sealed: &str) -> Result<()> {
    let path = "lumo/v1/masterkeys";
    let response = transport
        .send(Request::post_json(
            path,
            &serde_json::json!({ "MasterKey": sealed }),
        ))
        .await?;
    if !(200..300).contains(&response.status) {
        return Err(Error::Status {
            path: path.to_owned(),
            status: response.status,
        });
    }
    Ok(())
}

pub async fn spaces_page<T: Transport>(
    transport: &T,
    create_time_until: Option<i64>,
) -> Result<SpacesResponse> {
    let mut request = Request::get("lumo/v1/spaces");
    if let Some(until) = create_time_until {
        request = request.with_query("CreateTimeUntil", until.to_string());
    }
    get_json(transport, request).await
}

pub async fn space<T: Transport>(transport: &T, remote_id: &str) -> Result<SpaceResponse> {
    get_json(
        transport,
        Request::get(format!("lumo/v1/spaces/{remote_id}")),
    )
    .await
}

pub async fn conversation<T: Transport>(
    transport: &T,
    remote_id: &str,
) -> Result<ConversationResponse> {
    get_json(
        transport,
        Request::get(format!("lumo/v1/conversations/{remote_id}")),
    )
    .await
}

pub async fn latest_event_id<T: Transport>(transport: &T) -> Result<String> {
    let latest: LatestEventResponse =
        get_json(transport, Request::get("lumo/v1/events/latest")).await?;
    Ok(latest.event_id)
}

pub async fn events<T: Transport>(transport: &T, event_id: &str) -> Result<EventsResponse> {
    get_json(
        transport,
        Request::get(format!("lumo/v1/events/{event_id}")),
    )
    .await
}
