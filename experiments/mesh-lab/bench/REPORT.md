# Mesh lab benchmark sample

Runs: Windows host and a Docker Desktop Linux container, both optimized release builds; 5,000 deterministic lookups per topology. The storage workload used 128 nodes, eight 256 KiB payloads, 64 KiB ciphertext chunks, and three replicas. These are single-run samples, not a capacity guarantee.

| Nodes | Greedy p95 hops | Shortest-hop mean | Shortest-hop p95 | Greedy simulated delay | Shortest-hop simulated delay |
|---:|---:|---:|---:|---:|---:|
| 16 | 4 | 1.56 | 2 | 5.223 ms | 4.213 ms |
| 54 | 8 | 2.33 | 3 | 10.223 ms | 6.202 ms |
| 128 | 13 | 2.91 | 4 | 17.787 ms | 7.668 ms |
| 250 | 18 | 3.34 | 4 | 24.876 ms | 9.033 ms |
| 432 | 25 | 3.68 | 5 | 33.840 ms | 9.783 ms |

Both policies succeeded on 100% of queries. The graph has four primary links, up to two fallbacks, and maximum degree six. At 432 nodes, the graph's BFS shortest-hop oracle reduced p95 from 25 hops to 5. That is the mesh graph's path bound, not yet a running distributed routing protocol. The BFS oracle has whole-graph visibility and scans graph state per query; its low lookup rate (106k/s host, 225k/s container at 432 nodes) measures that search procedure, not packet forwarding after routes have converged. A deployed protocol would need to propagate route metrics/next-hop hints and benchmark convergence, steady-state forwarding, and recovery under churn.

The simulated delay uses deterministic per-link values between 0.25 and 5 ms. No packets were sent, so neither delay nor throughput is a network result. Host storage measured 77.70 MiB/s for encrypt-and-place and 555.66 MiB/s for read-and-decrypt; container storage measured 154.58 MiB/s and 799.43 MiB/s. Both runs showed 3.00x payload amplification. The failed peer held two chunks totaling 65,552 bytes; they were repaired in 0.338 ms on host and 0.348 ms in the container, with successful decryption afterward. The rates differ between single runs and do not establish that one environment is faster.

The raw host results are in `results.csv`; Docker results are in `results-docker.csv`.

## Data-center comparison

This graph is an overlay candidate for independently operated peers, not a replacement for a data-center switching fabric. The lattice has bounded degree and routes around peers; a production Clos fabric is deliberately provisioned for high bandwidth, many equal-cost paths, and short predictable fabric paths. Google's Jupiter paper describes multi-stage Clos fabrics with centralized configuration and reports more than 1 Pbps of bisection bandwidth across its deployments. An earlier fat-tree design study modeled 27,648 hosts and 576 equal-cost paths between hosts in different pods. Those are fabric-scale properties that this small overlay benchmark does not measure. [Jupiter Rising](https://research.google/pubs/jupiter-rising-a-decade-of-clos-topologies-and-centralized-control-in-googles-datacenter-network-2/), [Al-Fares et al., SIGCOMM 2008](https://cseweb.ucsd.edu/~vahdat/papers/sigcomm08.pdf).

The user-described neighbor registration/failure propagation is not implemented in this prototype. `heartbeat_all` changes link hints centrally, and repair is simulated with the complete in-memory mesh. Docker Compose ran successfully with exit code 0; inspection confirmed user `10001:10001`, `network=none`, read-only root, all capabilities dropped, `no-new-privileges`, 512 MiB memory, two CPU limit, 64 PID limit, read-only config, and the dedicated `/data` volume.
