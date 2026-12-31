# Vehicle profiles

Overview uses the same standard identification reads as the diagnostic report. Connecting alone leaves emissions discovery idle. Dashboards checks for a VIN on first discovery and again if the connection changes. Live readings come from the current connection's capabilities.

**Choose car** on the ribbon manages the choice for all screens. **Save car** writes the make, model and optional nickname alongside the scan project and ECUs in `cars.json`. Old entries with only a name and scan still open. **Edit car** retains the original scan. Opening a saved car resets the live ECU and fault state. The saved units cannot authorize writes.

The app stores a confirmed choice under `vehicle:<VIN>` in local webview storage and the dashboard selection under `vehicle:<VIN>:gauges`. **Forget vehicle** removes both, leaving saved cars, trips, logs and reports intact. Automatic recall requires a consistent live VIN. A car chosen before discovery can be confirmed once the VIN is available. Demo and connections without a reliable VIN support explicit saving and opening only.

## Make and model catalogue

The searchable [catalogue](../app/src/vehicleModels.json) works offline. Both the editor and the saved-car command validate pairs against it. A nickname never supplies the make or model.

Vehicle data by [VehiclesDB](https://vehiclesdb.com), [release 2026.12.2](https://github.com/vehiclesdb/vehiclesdb), CC BY 4.0. See [upstream credits](../NOTICE.md#vehicle-catalogue-credits). The list uses the make and model names from all car and van rows of `dist/vehicles.csv`, grouped by make with duplicates removed. It adds regional models from [Nissan](https://www.nissan.co.za/vehicles/discontinued-models.html) (Magnite, NP200, NP300 Hardbody), [Renault](https://www.renault.co.za/vehicles) (Kiger, Triber) and [Suzuki](https://www.suzukiauto.co.za/) (Dzire, S-Presso, Eeco, Vitara Brezza). Coverage varies by market and model year.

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
