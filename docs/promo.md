# diagally · From a warning light to a report you can share

Check engine light on? **diagally** helps Renault, Nissan and compatible Dacia
owners read fault codes, check which emissions self-tests have run and save a
PDF for the workshop. With a compatible adapter and OBD-II over CAN, you can
do all three without an ECU database.

Tracking a problem that comes and goes? Pick readings like coolant temperature
and engine speed, record a drive and review the graphs by car and day. Choose
from [700 measurements and states](pids.md), depending on what your car supports.

For DDT4All users, **Find closest matches** goes beyond comparing software
versions. When a control unit has no exact match in your database, diagally
tests possible matches with read-only requests and shows how many the unit
answered.

## Decoding speed

In a [software benchmark](../tools/benchmark_decode.py), diagally decoded
**9.7 times as many readings per second** as DDT4All. Both matched all 477
expected results.

| Decoder | Time for 95,400 readings | Readings per second |
| --- | ---: | ---: |
| diagally | 97.15 ms | 981,971 |
| DDT4All 3.1.9 | 939.45 ms | 101,548 |

Median of 11 runs on a Windows PC with a Ryzen 7 5800U. Each run repeated 477
synthetic readings 200 times. The test measures decoding only. Vehicle scan
times also depend on the adapter and car.

**[Try Demo → Connect → Scan](user-guide.md#try-it-without-a-car)** with no car or adapter.
