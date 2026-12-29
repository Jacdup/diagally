# diagally, a Rust port of DDT4All for Windows and Linux

diagally is an open-source desktop diagnostics app for Renault, Nissan and
compatible Dacia vehicles. It’s still in development. Demo mode lets you
explore the interface without a car or adapter.

Standard OBD-II checks over CAN work with an ELM327-compatible adapter
without an ECU database. You can read fault codes, see
which emissions self-tests have finished and save the results as HTML or PDF.

The dashboard lists the readings your car supports from a catalogue of 700
measurements and states. You can record a drive, review graphs by car and day
and export the data as CSV.

Vehicle-specific scans require your own ECU database. If there’s no exact
match for a control unit, DDT4All can suggest a match based on software
version. In diagally, you can also test candidate definitions with read-only
requests and see how many the unit answered.

In a decoding test on a Windows PC with a Ryzen 7 5800U, both programs
returned the expected values for all 477 synthetic readings. Each run
repeated that set 200 times. The median time over 11 runs was 97 ms for
diagally and 939 ms for DDT4All 3.1.9, a 9.7× difference in decoding speed.
The test excluded communication with the adapter and car, so it can’t tell
us how long a vehicle scan takes.
