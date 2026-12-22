
"use strict";

let dbPointTemp = 298.15;
let dbPointFixed = false;
let dbDimensionless = false;
let dbVisibility = new Map();
let dbChartObserver = null;
let dbChartFrame = 0;
let dbChartCleanup = null;

function evaluateNasa(row, temp, lowSide = temp < row.temps[1]) {
  if (!Number.isFinite(temp) || temp <= 0 || temp < row.temps[0] || temp > row.temps[2] ||
      row.status === "parse_error") return null;
  const [a,b,c,d,e,f,g] = lowSide ? row.low : row.high;
  const cp = a + temp * (b + temp * (c + temp * (d + temp * e)));
  const h = a + temp * (b/2 + temp * (c/3 + temp * (d/4 + temp * e/5))) + f/temp;
  const s = a * Math.log(temp) + temp * (b + temp * (c/2 + temp * (d/3 + temp * e/4))) + g;
  return [cp,h,s].every(Number.isFinite) ? {cp,h,s,g:h-s} : null;
}

function dbValues(row, temp, lowSide) {
  const value = evaluateNasa(row,temp,lowSide);
  if (!value) return null;
  const {cp,h,s,g} = value;
  return dbDimensionless ? [cp,h,s,g] :
    [cp * R_GAS,h * R_GAS * temp / 1000,s * R_GAS,g * R_GAS * temp / 1000];
}

const dbUnitsList = () => dbDimensionless ? ["Cp/R","H/RT","S/R","G/RT"] :
  ["J/(mol·K)","kJ/mol","J/(mol·K)","kJ/mol"];
const dbColor = index => ["var(--accent)","var(--product)","var(--solved)","var(--warning)","var(--secondary)"][index % 5];
const dbDash = index => ["","6 4","2 4","8 4 2 4","12 4"][Math.floor(index / 5) % 5];
const dbDelta = (value, base, samePressure) => value && base && samePressure
  ? value.map((v,i) => v - base[i]) : null;

function dbChartMarkup(records,winner) {
  const labels = dbUnitsList();
  const metric = dbMetricsNames[dbPlotMetric] + " · " + labels[dbPlotMetric];
  return '<div class="db-legend">' + records.map((row,i) =>
    '<button data-db-legend="' + i + '" aria-pressed="' + (dbVisibility.get(row.id) !== false) + '">' +
    '<i style="--swatch:' + dbColor(i) + ';border-top-style:' + (dbDash(i) ? "dashed" : "solid") + '"></i>' +
    escapeHtml(dbSourceLabel(row.source)) + (row.id === winner ? " · " + bi("Benchmark","基准") : "") + '</button>').join("") +
    '</div><div class="db-charts"><h3>' + metric + '</h3><div class="db-plot-scroll"><svg class="db-plot" role="img" aria-label="' +
    metric + '"></svg></div><h3>Δ ' + metric + '</h3><div class="db-plot-scroll"><svg class="db-plot" role="img" aria-label="Δ ' +
    metric + '"></svg></div></div><section id="dbPoint"><div class="db-point-controls">' +
    '<label>T / K <input id="dbPointT" type="number" step="any" value="' + (Number.isFinite(dbPointTemp) ? dbPointTemp : "") + '"></label>' +
    [298.15,1000,2000].map(temp => '<button data-db-temp="' + temp + '">' + temp + '</button>').join("") +
    '<select id="dbUnits" aria-label="' + bi("Units","单位") + '">' + dbOption("si","SI") +
    dbOption("reduced",bi("Dimensionless","无量纲")) + '</select><button id="dbPointCopy">' +
    bi("Copy Point TSV","复制单点 TSV") + '</button></div><div id="dbPointMessage" role="status" class="meta"></div>' +
    '<div class="db-point-scroll"><table id="dbPointTable"></table></div></section>';
}

function dbSamples(row, reference) {
  if (reference && row.pressure !== reference.pressure) return [];
  const lo = Math.max(row.temps[0],reference?.temps[0] ?? 0);
  const hi = Math.min(row.temps[2],reference?.temps[2] ?? Infinity);
  if (lo > hi) return [];
  const cuts = [...new Set([lo,...[row.temps[1],reference?.temps[1]].filter(t => t > lo && t < hi),hi])].sort((a,b) => a-b);
  if (lo === hi) cuts.push(hi);
  return cuts.slice(1).map((end,index) => {
    const start = cuts[index], mid = (start+end)/2;
    return Array.from({length:129},(_,i) => {
      const temp = i === 128 ? end : start + (end-start)*i/128;
      const value = dbValues(row,temp,mid < row.temps[1]);
      const base = reference && dbValues(reference,temp,mid < reference.temps[1]);
      return [temp,(reference ? dbDelta(value,base,true) : value)?.[dbPlotMetric]];
    });
  });
}

function dbTick(value, small) {
  if (value === 0) return "0";
  if (small || Math.abs(value) < 0.01 || Math.abs(value) > 99999) return value.toExponential(2);
  return Number(value.toPrecision(5)).toString();
}

function dbPlot(svg, records, reference, delta, limits) {
  const w = Math.max(420,svg.parentElement.clientWidth);
  const h = Math.max(206,svg.clientHeight);
  const frame = chartGeometry(w,h);
  const {L,R,B,H} = frame;
  const [low,high] = limits;
  const curves = records.map(row => dbVisibility.get(row.id) === false || (delta && !reference)
    ? [] : dbSamples(row,delta ? reference : null));
  const values = curves.flat(2).map(point => point[1]).filter(Number.isFinite);
  if (delta || !values.length) values.push(0);
  let min = values.reduce((a,b) => Math.min(a,b),Infinity), max = values.reduce((a,b) => Math.max(a,b),-Infinity);
  const pad = max === min ? Math.max(0.01,Math.abs(min)*0.05) : (max-min)*0.05;
  min -= pad; max += pad;
  const x = temp => L + (R-L)*(temp-low)/(high-low);
  const y = value => B - H*(value-min)/(max-min);
  const graph = chartTicks(frame, (px,py,i) =>
    svgLabel(px,B+17,dbTick(low+(high-low)*i/5,w < 450 && high > 10000)) +
    svgLabel(L-8,py+4,dbTick(min+(max-min)*i/5,false),"end"),"var(--border-subtle)");
  const paths = curves.map((curve,i) => {
    const data = curve.map(segment => {
      let move = true;
      return segment.map(([temp,value]) => {
        if (!Number.isFinite(value)) { move = true; return ""; }
        const cmd = move ? "M" : "L";
        move = false;
        return cmd + x(temp).toFixed(3) + " " + y(value).toFixed(3);
      }).join("");
    }).join("");
    return data ? svgPath(data,dbColor(i),records[i].id === reference?.id ? 3 : 2,dbDash(i)) : "";
  }).join("");
  svg.setAttribute("viewBox","0 0 " + w + " " + h);
  svg.innerHTML = graph + (delta ? svgPath("M"+L+" "+y(0)+"H"+R,"var(--border-default)") : "") +
    paths + svgLabel((L+R)/2,h-7,"T / K") + '<g data-db-cursor="fixed"></g><g data-db-cursor="hover"></g>';
  return {...frame,x,y,delta,min,max,low,high};
}

function pointRows(records, reference) {
  const units = dbUnitsList();
  const names = dbMetricsNames.map((m,i) => m + " [" + units[i] + "]");
  const heading = ["source","entry_id","p_ref_Pa","T_K","benchmark",...names,...names.map(m => "Δ" + m)];
  const base = reference && dbValues(reference,dbPointTemp);
  const values = records.map(row => {
    const value = dbValues(row,dbPointTemp);
    const delta = dbDelta(value,base,row.pressure === reference?.pressure);
    return [dbSourceLabel(row.source),row.id,row.pressure,dbPointTemp,row.id === reference?.id ? "yes" : "no",
      ...(value || Array(4).fill(null)),...(delta || Array(4).fill(null))];
  });
  return {heading,values};
}

function renderDbPoint(records,reference) {
  const {heading,values} = pointRows(records,reference);
  const hasPoint = values.some(row => Number.isFinite(row[5]));
  const useExp = heading.map((_,i) => values.some(row => typeof row[i] === "number" &&
    (Math.abs(row[i]) >= 1e6 || (row[i] !== 0 && Math.abs(row[i]) < 1e-5))));
  const valid = Number.isFinite(dbPointTemp) && dbPointTemp > 0;
  const label = (value,i) => typeof value === "number" && Number.isFinite(value)
    ? useExp[i] ? value.toExponential(6) : value.toFixed(6) : value == null || !Number.isFinite(value) && typeof value === "number" ? "—" : value;
  $("dbPointMessage").textContent = !valid ? bi("Enter a positive finite temperature.", "请输入正的有限温度。") :
    records.some(row => reference && row.pressure !== reference.pressure) ?
      bi("Reference pressures differ. The corresponding Δ cells are blank.", "参考压力不同，对应差值留空。") :
      !reference ? bi("No benchmark available.", "无可用基准。") : "";
  $("dbPointTable").innerHTML = "<thead><tr>" + heading.map(text => "<th>" + escapeHtml(text) + "</th>").join("") +
    "</tr></thead><tbody>" + (valid ? values.map((row,j) =>
      "<tr>" + row.map((value,i) => '<td' + (i >= 2 && i !== 4 ? ' class="db-number"' : '') +
        (i === 1 ? ' title="' + escapeHtml(records[j].id) + '"' : '') + ">" +
        escapeHtml(value == null && i === 5 && !dbValues(records[j],dbPointTemp)
          ? "— (" + records[j].temps[0] + "–" + records[j].temps[2] + " K)" : label(value,i)) + "</td>").join("") +
        "</tr>").join("") : "") + "</tbody>";
  $("dbPointCopy").disabled = !hasPoint;
  $("dbPointCopy").onclick = () => dbAction(async () => {
    if (!hasPoint) return;
    const rows = [heading,...values].map(row => row.map(exportCell));
    const text = await invoke("format_export",{rows,format:"tsv"});
    await navigator.clipboard.writeText(text);
    toast(t("toast.copiedTsv",{n:records.length}));
  });
}

function stopDbCharts() {
  dbChartObserver?.disconnect();
  dbChartObserver = null;
  cancelAnimationFrame(dbChartFrame);
  dbChartCleanup?.();
  dbChartCleanup = null;
  $("dbTip").hidden = true;
}

function wireDbCharts(records,winner) {
  const reference = records.find(row => row.id === winner);
  const plots = all("#detail .db-plot");
  const limits = [Math.min(...records.map(r => r.temps[0])), Math.max(...records.map(r => r.temps[2]))];
  if (!limits.every(Number.isFinite) || limits[1] <= limits[0]) return;
  let frames = [], pointer = null;
  const tip = $("dbTip");
  function fixed() {
    plots.forEach((svg,i) => {
      const f = frames[i];
      if (!f) return;
      const show = dbPointFixed && dbPointTemp >= f.low && dbPointTemp <= f.high;
      const x = f.x(dbPointTemp);
      svg.querySelector('[data-db-cursor="fixed"]').innerHTML = show ?
        svgPath("M"+x+" "+(f.B-f.H)+"V"+f.B,"var(--border-focus)",1,"5 4") : "";
    });
  }
  function clear() {
    pointer = null;
    tip.hidden = true;
    plots.forEach(svg => {
      const group = svg.querySelector('[data-db-cursor="hover"]');
      if (group) group.innerHTML = "";
    });
  }
  function hover(event,index) {
    const svg = plots[index], f = frames[index];
    const matrix = svg.getScreenCTM();
    if (!matrix || !f) return;
    const p = new DOMPoint(event.clientX,event.clientY).matrixTransform(matrix.inverse());
    if (p.x < f.L || p.x > f.R || p.y < f.B-f.H || p.y > f.B) { clear(); return; }
    const temp = f.low + (f.high-f.low)*(p.x-f.L)/(f.R-f.L);
    pointer = {x:event.clientX,y:event.clientY,temp};
    const base = reference && dbValues(reference,temp);
    const series = records.map(row => {
      const value = dbValues(row,temp);
      return {value,delta:dbDelta(value,base,row.pressure === reference?.pressure)};
    });
    plots.forEach((plot,i) => {
      const g = frames[i], x = g.x(temp);
      plot.querySelector('[data-db-cursor="hover"]').innerHTML =
        svgPath("M"+x+" "+(g.B-g.H)+"V"+g.B,"var(--secondary)",1,"4 4") +
        (i === index ? svgPath("M"+g.L+" "+p.y+"H"+g.R,"var(--secondary)",1,"4 4") : "") +
        series.map((point,j) => {
          const value = (g.delta ? point.delta : point.value)?.[dbPlotMetric];
          if (!Number.isFinite(value) || dbVisibility.get(records[j].id) === false) return "";
          return '<circle cx="' + x + '" cy="' + g.y(value) + '" r="3" fill="' + dbColor(j) + '"/>';
        }).join("");
    });
    const unit = dbUnitsList()[dbPlotMetric];
    tip.innerHTML = '<b>' + temp.toFixed(2) + ' K · ' + dbMetricsNames[dbPlotMetric] + ' [' + unit + ']</b>' +
      series.map((values,i) => '<div>' + escapeHtml(dbSourceLabel(records[i].source)) + " · " +
        (values.value?.[dbPlotMetric].toPrecision(8) ?? "—") + " · Δ " +
        (values.delta?.[dbPlotMetric].toPrecision(8) ?? "—") + "</div>").join("");
    tip.hidden = false;
    place();
  }
  function place() {
    if (!pointer) return;
    const {x,y} = pointer;
    placePopover(tip,{left:x-4,right:x+4,top:y-4,bottom:y+4});
  }
  function draw() {
    if (view !== "species" || !plots[0].isConnected) return;
    frames = plots.map((svg,i) => dbPlot(svg,records,reference,Boolean(i),limits));
    fixed();
    clear();
  }
  function update(temp) {
    dbPointTemp = temp;
    dbPointFixed = Number.isFinite(temp) && temp > 0;
    $("dbPointT").value = Number.isFinite(temp) ? temp : "";
    renderDbPoint(records,reference);
    fixed();
  }
  $("dbUnits").value = dbDimensionless ? "reduced" : "si";
  $("dbUnits").onchange = event => { dbDimensionless = event.target.value === "reduced"; renderDbDetail(); };
  $("dbPointT").onchange = event => update(event.target.valueAsNumber);
  $("dbPointT").onkeydown = event => {
    if (event.key === "Enter" && !event.isComposing) { event.preventDefault(); update(event.target.valueAsNumber); }
  };
  all("[data-db-temp]",$("dbPoint")).forEach(button => button.onclick = () => update(Number(button.dataset.dbTemp)));
  all("[data-db-legend]",$("detail")).forEach(button => button.onclick = () => {
    const row = records[Number(button.dataset.dbLegend)];
    dbVisibility.set(row.id,dbVisibility.get(row.id) === false);
    button.setAttribute("aria-pressed",String(dbVisibility.get(row.id)));
    draw();
  });
  plots.forEach((svg,i) => {
    svg.onpointermove = event => hover(event,i);
    svg.onpointerleave = clear;
    svg.onclick = event => {
      hover(event,i);
      if (pointer) update(clamp(Math.round(pointer.temp*100)/100,...limits));
    };
  });
  const schedule = () => { cancelAnimationFrame(dbChartFrame); dbChartFrame = requestAnimationFrame(draw); };
  dbChartObserver = new ResizeObserver(schedule);
  plots.forEach(svg => dbChartObserver.observe(svg.parentElement));
  window.addEventListener("scroll",place,true);
  visualViewport?.addEventListener("resize",schedule);
  dbChartCleanup = () => {
    window.removeEventListener("scroll",place,true);
    visualViewport?.removeEventListener("resize",schedule);
  };
  renderDbPoint(records,reference);
  draw();
}

