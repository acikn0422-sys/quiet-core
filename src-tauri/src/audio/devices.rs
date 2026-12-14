use cpal::traits::{DeviceTrait, HostTrait};

use crate::models::audio::{AudioDeviceInfo, AudioDeviceList};

/// Query a fresh snapshot on every call; device handles never outlive discovery.
pub fn list_output_devices() -> Result<AudioDeviceList, String> {
    let host = cpal::default_host();
    let host_name = host.id().name().to_owned();
    let default_id = host.default_output_device().map(|device| {
        device
            .id()
            .map(|id| id.to_string())
            .map_err(|error| error.to_string())
    });
    let outputs = host
        .output_devices()
        .map_err(|error| format!("Could not enumerate {host_name} output devices: {error}"))?;

    let snapshots = outputs.map(|device| DeviceSnapshot {
        id: device
            .id()
            .map(|id| id.to_string())
            .map_err(|error| error.to_string()),
        name: device
            .description()
            .map(|description| description.name().to_owned())
            .map_err(|error| error.to_string()),
        config: device
            .default_output_config()
            .map(|config| {
                (
                    config.channels(),
                    config.sample_rate(),
                    format!("{:?}", config.sample_format()),
                )
            })
            .map_err(|error| error.to_string()),
    });
    Ok(collect_outputs(host_name, default_id, snapshots))
}

// Keep query outcomes separate so failure handling can be tested without hardware.
struct DeviceSnapshot {
    id: Result<String, String>,
    name: Result<String, String>,
    config: Result<(u16, u32, String), String>,
}

fn collect_outputs(
    host: String,
    default_id: Option<Result<String, String>>,
    snapshots: impl IntoIterator<Item = DeviceSnapshot>,
) -> AudioDeviceList {
    let mut result = AudioDeviceList {
        host,
        has_default_device: default_id.is_some(),
        default_device_id: None,
        devices: Vec::new(),
        warnings: Vec::new(),
    };
    match default_id {
        Some(Ok(id)) => result.default_device_id = Some(id),
        Some(Err(error)) => result.warnings.push(format!(
            "Could not identify the default output device: {error}"
        )),
        None => {}
    }

    for snapshot in snapshots {
        let id = match snapshot.id {
            Ok(id) => id,
            Err(error) => {
                // Never invent an unstable identity from a name or list index.
                result.warnings.push(format!(
                    "Skipped an output device whose stable ID could not be read: {error}"
                ));
                continue;
            }
        };
        let name = match snapshot.name {
            Ok(name) if !name.trim().is_empty() => name,
            Ok(_) => {
                result
                    .warnings
                    .push(format!("Output device {id} has no readable name."));
                "Unnamed output device".to_owned()
            }
            Err(error) => {
                result.warnings.push(format!(
                    "Could not read the name of output device {id}: {error}"
                ));
                "Unnamed output device".to_owned()
            }
        };
        let (channels, sample_rate, sample_format) = match snapshot.config {
            Ok((channels, rate, format)) => (Some(channels), Some(rate), Some(format)),
            Err(error) => {
                result.warnings.push(format!(
                    "Could not read the default output configuration for {name} ({id}): {error}"
                ));
                (None, None, None)
            }
        };
        result.devices.push(AudioDeviceInfo {
            is_default: result.default_device_id.as_deref() == Some(id.as_str()),
            id,
            name,
            channels,
            sample_rate,
            sample_format,
        });
    }
    if result.default_device_id.is_some() && !result.devices.iter().any(|device| device.is_default)
    {
        result.warnings.push("The default output device is missing from this snapshot. It may have disconnected; refresh to query again.".to_owned());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(id: &str) -> DeviceSnapshot {
        DeviceSnapshot {
            id: Ok(id.to_owned()),
            name: Ok("Same speaker name".to_owned()),
            config: Ok((2, 48_000, "F32".to_owned())),
        }
    }

    #[test]
    fn default_matches_identity_even_when_names_are_identical() {
        let list = collect_outputs(
            "Test".into(),
            Some(Ok("b".into())),
            [snapshot("a"), snapshot("b")],
        );
        assert!(!list.devices[0].is_default);
        assert!(list.devices[1].is_default);
        assert!(list.warnings.is_empty());
    }

    #[test]
    fn no_default_keeps_available_devices() {
        let list = collect_outputs("Test".into(), None, [snapshot("a")]);
        assert!(!list.has_default_device);
        assert!(list.default_device_id.is_none());
        assert_eq!(list.devices.len(), 1);
        assert!(!list.devices[0].is_default);
    }

    #[test]
    fn failed_default_id_is_distinct_from_no_default() {
        let list = collect_outputs(
            "Test".into(),
            Some(Err("disconnected".into())),
            [snapshot("a")],
        );
        assert!(list.has_default_device);
        assert!(list.default_device_id.is_none());
        assert_eq!(list.devices.len(), 1);
        assert_eq!(list.warnings.len(), 1);
    }

    #[test]
    fn metadata_failures_keep_partial_device_and_later_devices() {
        let mut partial = snapshot("b");
        partial.name = Err("name unavailable".into());
        partial.config = Err("config unavailable".into());
        let list = collect_outputs(
            "Test".into(),
            Some(Ok("b".into())),
            [snapshot("a"), partial, snapshot("c")],
        );
        assert_eq!(list.devices.len(), 3);
        assert_eq!(list.devices[1].name, "Unnamed output device");
        assert!(list.devices[1].is_default);
        assert!(list.devices[1].channels.is_none());
        assert!(list.devices[1].sample_rate.is_none());
        assert!(list.devices[1].sample_format.is_none());
        assert_eq!(list.devices[2].sample_rate, Some(48_000));
        assert_eq!(list.warnings.len(), 2);
    }

    #[test]
    fn failed_stable_id_skips_only_that_device() {
        let mut missing = snapshot("b");
        missing.id = Err("disconnected".into());
        let list = collect_outputs("Test".into(), None, [snapshot("a"), missing, snapshot("c")]);
        assert_eq!(
            list.devices
                .iter()
                .map(|device| device.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c"]
        );
        assert_eq!(list.warnings.len(), 1);
    }

    #[test]
    fn disappearing_default_does_not_mark_another_device() {
        let list = collect_outputs("Test".into(), Some(Ok("gone".into())), [snapshot("a")]);
        assert!(!list.devices[0].is_default);
        assert_eq!(list.warnings.len(), 1);
    }

    #[test]
    fn empty_list_serializes_as_a_valid_ipc_response() {
        let list = collect_outputs("Test".into(), None, []);
        assert_eq!(
            serde_json::to_value(list).expect("serializable DTO"),
            serde_json::json!({
                "host": "Test", "hasDefaultDevice": false, "defaultDeviceId": null, "devices": [], "warnings": []
            })
        );
    }

    #[test]
    fn partial_device_serializes_camel_case_and_null_configuration() {
        let mut partial = snapshot("a");
        partial.config = Err("unavailable".into());
        let list = collect_outputs("Test".into(), Some(Ok("a".into())), [partial]);
        let value = serde_json::to_value(list).expect("serializable DTO");
        assert_eq!(
            value["devices"][0],
            serde_json::json!({
                "id": "a", "name": "Same speaker name", "isDefault": true,
                "channels": null, "sampleRate": null, "sampleFormat": null
            })
        );
    }

    #[test]
    #[ignore = "queries real output hardware; run explicitly with --ignored --nocapture"]
    fn real_output_devices_smoke() {
        let list = list_output_devices().expect("host enumeration should succeed");
        println!(
            "{}",
            serde_json::to_string_pretty(&list).expect("serializable DTO")
        );
        for device in &list.devices {
            let parsed: cpal::DeviceId = device.id.parse().expect("stable ID should round trip");
            assert_eq!(parsed.to_string(), device.id);
            assert!(!device.name.is_empty());
            assert_eq!(
                device.is_default,
                list.default_device_id.as_deref() == Some(device.id.as_str())
            );
        }
    }
}
