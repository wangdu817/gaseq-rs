# W7 qualification overlay

The locked root targets gaseq-qual through gaseq-shell. The runners copy the source into a W7 scratch tree and replace only that copy of the qualification entry point. The new CLI forwards existing qualification invocations unchanged. With --leak-test [N [INPUT_DIRECTORY]], it defaults to 10,000 lifecycles and prints an exit-code-bearing JSON receipt to stdout. An iteration count too short to measure after 2,000 returns a failing gate receipt.

Run Windows from the repository with pwsh -NoProfile -File crates/gaseq-qual/verify_windows.ps1. The final Windows portable verifier is scripts/verify_g4_portable.ps1.

On the pinned VM, run scripts/verify_g4_linux.sh with the source-root, W1 VM directory and optional output directory within the W1 VM directory. For a full VM disk, run the PowerShell wrapper run_linux_vm.ps1 from Windows. The wrapper uses an unprivileged tmpfs under the VM's authorized tmp directory, starts the workload in a network namespace, and copies back an archive containing only named Linux evidence. The source archive excludes app source, portable stages, and build outputs.

verify_receipts.py recomputes the endpoint deltas and least-squares slopes, validates both baseline regressions, validates the SPDX 2.3 schema and checks the locked root files. create_sbom.py uses the captured VM Conda metadata, both lockfiles, checksum-verified crate archives, the W5 staging payload and live Linux hashes. fetch_crate_archives.py can repopulate the W7 crate cache using those checksums.

The Conda metadata input _vm_meta.json contains the real VM linux-64 package records and associated notice text. Files prefixed _gcc_ retain upstream GCC 16.2.0 license texts. The SPDX schema and license/exception lists prefixed _spdx- come from the SPDX 2.3 spec and SPDX License List Data v3.28.0.
