# Vehicle profiles

Overview uses the same standard identification reads as the diagnostic report. Connecting alone leaves emissions discovery idle. Dashboards checks for a VIN on first discovery and again if the connection changes. Live readings come from the current connection's capabilities.

The app stores a confirmed make and model under `vehicle:<VIN>` in local webview storage and the dashboard selection under `vehicle:<VIN>:gauges`. **Forget vehicle** removes both. Saved scans, trips, logs and reports are independent. An adapter address, a saved scan or a database match cannot restore a profile. A manual choice without a reliable VIN lasts only while the same identity and connection remain active. Demo never looks up a saved profile.

The previous shared dashboard selection supplies defaults. Changes in Demo or on an unconfirmed vehicle stay in memory for that identity and connection. Confirming a reliable VIN saves any gauge choices already made for that VIN.

## Offline suggestions

The small prefix table in [vehicleProfiles.ts](../app/src/vehicleProfiles.ts) offers editable hints. It does not send a VIN to a lookup service. Manufacturers can share production facilities and change codes between markets. A make alone leaves the model blank.

| Hint | Prefix reference |
| --- | --- |
| Renault and two Clio variants | [UK MOT guidance for Renault](https://www.gov.uk/government/publications/testing-advice-for-specific-vehicles-guidance-for-mot-testers/testing-advice-for-cars-and-passenger-vehicles-guidance-for-mot-testers#renault) |
| Dacia Duster | [Duster chassis table](https://fagel.de/produkte/schluessel/autoschluessel/dacia-duster-autoschluessel) |
| Nissan | [Nissan vehicle identification guide, page 8](https://www.nissan.co.uk/content/dam/Nissan/gb/vehicles/first-responders/Nissan_Qashqai_e-Power_SUV_2025_5d_Hybrid_EN_ERG.pdf#page=8) |
| Suzuki and one Swift variant | [Queensland Government Gazette, 11 October 2024, page 294](https://www.publications.qld.gov.au/ckan-publications-attachments-prod/resources/65edf020-773a-43dd-be9a-1efcbdab2416/11.10.2024-combined.pdf?ETag=6210c85c93a05ed83dbaa2bd7b4f5dcb#page=30) |

The confirmed choice takes precedence over a hint. The app suggests a project only if exactly one database name starts with the complete make and model. Selecting a project and starting a scan are separate actions. Profile data stays outside the control unit write checks.
