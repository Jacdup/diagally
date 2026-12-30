# Diagally, a Rust port of DDT4All for Windows and Linux

Introducing Diagally, a cross-platform Rust port of DDT4All, with more features.

Diagally is an open-source desktop diagnostics app for Renault, Nissan and
compatible Dacia vehicles, supporting USB, Bluetooth, Wifi, and Ethernet (DoiP) adapters, with a demo mode that can be used to explore the app without a connected adapter.

Standard OBD-II checks over CAN work with an ELM327-compatible adapter
without an ECU database. You can read fault codes, see
which emissions self-tests have finished and save the results as HTML or PDF.

The dashboard lists the readings your car supports from a catalogue of 700
measurements and states. You can record a drive, review graphs by car and day
and export the data as CSV.

Vehicle-specific scans require your own ECU database. If there’s no exact
match for a control unit, DDT4All can suggest a match based on software
version. Diagally lets you scan ECUs and find the closest matches without any manual searching. This search tests candidate definitions with read-only
requests and see how many the unit answered.

## Feature parity

Diagally includes 477 tests based on DDT4All decoding semantics. Each read and write is tested against what DDT4All would produce.

## Performance

In a decoding test on a Windows PC with a Ryzen 7 5800U, both programs
returned the expected values for all 477 synthetic readings. Each run
repeated that set 200 times. The table shows the median of 11 runs.

| Decoder | Time for 95,400 readings | Readings per second |
| --- | ---: | ---: |
| diagally | 97.15 ms | 981,971 |
| DDT4All 3.1.9 | 939.45 ms | 101,548 |

Diagally decodes 9.7 times as many readings per second as DDT4All.
The test excludes communication with the adapter and car, so it doesn't account for how long the vehicle takes to respond.
