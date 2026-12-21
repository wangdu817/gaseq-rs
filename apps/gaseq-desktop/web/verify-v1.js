async function verifyV1(action) {
  if (!["mixed", "offline", "legacy"].includes(action)) return;
  const dir = await invoke("get_evidence_dir");
  const mixedPath = dir + "\\verify_mixed.gaseq.json";
  let receipt;
  if (action === "mixed") {
    const id = dbState?.sources.find(source => source.id.startsWith("import:"))?.id;
    const vinylidene = dbState?.list.some(row => row[0].toLowerCase() === "c2h2 vinylidene");
    if (!id) throw Error("Local .dat import unavailable for verification.");
    for (const [key, expected] of [["CH4", "builtin:c3mech_v4.2.0"], ["H2", id]]) {
      await refreshThermo(key);
      const row = dbState.records.find(record => record.source === expected);
      if (!row) throw Error("Missing verified candidate " + key + " / " + expected);
      dbConfig.benchmarks[key] = [expected, row.id];
    }
    const {applied, result} = await applyThermo(false);
    const saved = await saveProjectDialog(mixedPath);
    receipt = {applied, saved, result, vinylidene};
  } else {
    const path = action === "offline" ? mixedPath : String(boot.openProject || "");
    const opened = await openProjectDialog(path);
    const result = opened?.ok ? await runSolve({silent:true}) : null;
    const upgraded = action === "legacy" && opened?.ok ?
      await saveProjectDialog(dir + "/verify_legacy_upgraded.gaseq.json") : null;
    receipt = {opened, result, upgraded};
  }
  await invoke("report_evidence", {kind:"v1_" + action + ".json", payload:JSON.stringify(receipt,null,2)});
}
