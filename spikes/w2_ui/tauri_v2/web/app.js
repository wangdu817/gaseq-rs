import { encode, number, preview } from './tsv.js';
const { invoke } = __TAURI__.core;
const el = (id) => document.getElementById(id);
const status = (text) => { el('status').textContent = text; };
const input = (id) => el(id);
const dialog = el('paste-dialog');
const save = (kind, data) => invoke('save_artifact', { kind, data });
const data = await invoke('bootstrap');
const fmt = (value) => value === 0 ? '0.0000e+0' : value.toExponential(4);
const numeric = (value) => {
    if (value === undefined)
        return '—';
    const [whole, part] = fmt(value).split('.');
    return '<span class="num"><span class="whole">' + whole + '</span><span>.</span><span>' + part + '</span></span>';
};
const feedHtml = ['H<sub>2</sub>', 'O<sub>2</sub>', 'H<sub>2</sub>O', 'Ar'];
const feedValues = [2, 1, 0, 7];
let result;
let undo;
let staged;
let busy = false;
let composing = false;
let page = 'equilibrium';
let selected = data.species;
let chart;
let revision = 0;
el('reactants').innerHTML = feedHtml.map((label, i) => '<div class="equ-row"><label for="feed' + i + '">' + label +
    '</label><input id="feed' + i + '" aria-label="' + data.ids[i] + ' amount in kmol" value="' + feedValues[i] + '"></div>').join('');
const fields = feedValues.map((_, i) => input('feed' + i));
function showResult() {
    el('products').innerHTML = feedHtml.map((label, i) => '<div class="equ-row"><span>' + label +
        '</span><span>' + numeric(result?.product_amounts[i]) + '</span></div>').join('');
    el('properties').innerHTML = data.properties.map((label, i) => '<tr><td>' + numeric(result?.reactants[i]) +
        '</td><td>' + label + '</td><td>' + numeric(result?.products[i]) + '</td></tr>').join('');
    el('detail-version').textContent = result ?
        'Cantera ' + result.version + ' · Catalog ' + result.catalog_hash + ' · Δn elements ' + result.residual_kmol.toExponential(3) + ' kmol' : '';
}
function current() {
    const amounts = fields.map(field => number(field.value));
    const temperature = number(input('temp').value), pressure = number(input('pressure').value);
    if (temperature < 200 || temperature > 6000 || pressure <= 0 ||
        amounts.some(v => v < 0) || !Number.isFinite(amounts.reduce((a, b) => a + b, 0)) ||
        !amounts.some(v => v > 0))
        throw Error('Require 200–6000 K, positive pressure and finite positive feed total');
    return { temperature, pressure, amounts };
}
function invalidate() {
    revision++;
    result = undefined;
    showResult();
    status('Edited');
    try {
        const { amounts } = current();
        el('phi').textContent = amounts[0] > 0 && amounts[1] > 0 ? 'Φ auto ' + (amounts[0] / (2 * amounts[1])).toFixed(3) : 'Φ —';
    }
    catch {
        el('phi').textContent = 'Φ —';
    }
}
async function calculate() {
    if (busy || composing || dialog.open)
        return;
    try {
        const request = current(), submitted = revision;
        busy = true;
        status('Solving TP…');
        el('compute').disabled = true;
        const answer = await invoke('solve_tp', { case: request });
        if (submitted !== revision)
            return;
        result = answer;
        showResult();
        status('Solved · Cantera ' + answer.version);
        return answer;
    }
    catch (error) {
        status(String(error));
    }
    finally {
        busy = false;
        el('compute').disabled = false;
    }
}
function pageTo(name) {
    page = name;
    for (const button of document.querySelectorAll('nav button')) {
        const active = button.dataset.page === name;
        if (active)
            button.setAttribute('aria-current', 'page');
        else
            button.removeAttribute('aria-current');
        el(button.dataset.page).hidden = !active;
    }
    if (name === 'sweep')
        requestAnimationFrame(draw);
    if (name === 'species')
        renderSpecies();
}
document.querySelectorAll('nav button').forEach(b => b.onclick = () => pageTo(b.dataset.page));
el('compute').onclick = () => { void calculate(); };
for (const field of [...fields, input('temp'), input('pressure')]) {
    field.onfocus = () => { field.dataset.before = field.value; };
    field.oninput = invalidate;
}
document.addEventListener('compositionstart', () => { composing = true; });
document.addEventListener('compositionend', () => { composing = false; });
document.addEventListener('keydown', event => {
    if (event.isComposing || composing || event.keyCode === 229)
        return;
    if (event.key === 'F10' && !event.repeat && !dialog.open) {
        event.preventDefault();
        void calculate();
        return;
    }
    const target = event.target;
    if (!(target instanceof HTMLInputElement) || target.type === 'checkbox')
        return;
    if (event.key === 'Enter') {
        event.preventDefault();
        target.blur();
    }
    if (event.key === 'Escape') {
        target.value = target.dataset.before ?? target.value;
        target.dispatchEvent(new Event('input'));
        target.blur();
    }
});
el('details').onclick = () => { el('drawer').hidden = !el('drawer').hidden; };
el('theme').onclick = () => {
    const light = document.documentElement.classList.toggle('light');
    el('theme').textContent = light ? 'Dark theme' : 'Light theme';
    if (page === 'sweep')
        draw();
};
el('paste').onclick = () => {
    staged = undefined;
    el('preview').textContent = '';
    el('apply').disabled = true;
    dialog.showModal();
};
el('paste-text').oninput = () => {
    staged = undefined;
    el('preview').textContent = '';
    el('apply').disabled = true;
};
el('validate').onclick = () => {
    try {
        staged = preview(el('paste-text').value, data.ids, current().amounts);
        el('preview').textContent = staged.map((v, i) => data.ids[i] + '  ' + v + ' kmol').join('\n');
    }
    catch (error) {
        staged = undefined;
        el('preview').textContent = String(error);
    }
    el('apply').disabled = !staged;
};
el('apply').onclick = () => {
    if (!staged)
        return;
    undo = fields.map(field => field.value);
    staged.forEach((v, i) => { fields[i].value = String(v); });
    dialog.close();
    invalidate();
    el('undo').disabled = false;
};
el('undo').onclick = () => {
    undo?.forEach((v, i) => { fields[i].value = v; });
    undo = undefined;
    invalidate();
    el('undo').disabled = true;
};
el('cancel').onclick = () => dialog.close();
el('copy').onclick = async () => {
    try {
        const rows = current().amounts.map((v, i) => [data.ids[i], v]);
        await navigator.clipboard.writeText(encode(rows));
        status('TSV copied');
    }
    catch (error) {
        status(String(error));
    }
};
const scroller = el('scroller'), virtual = el('virtual');
const rowHeight = 26;
function renderSpecies() {
    const start = Math.max(0, Math.floor(scroller.scrollTop / rowHeight) - 2);
    const end = Math.min(selected.length, start + Math.ceil(scroller.clientHeight / rowHeight) + 5);
    virtual.style.height = (selected.length * rowHeight) + 'px';
    el('count').textContent = selected.length + ' / 500 rows';
    virtual.replaceChildren(...selected.slice(start, end).map((row, i) => {
        const item = document.createElement('div');
        item.className = 'species-row';
        item.style.top = ((start + i) * rowHeight) + 'px';
        const label = document.createElement('span'), raw = document.createElement('code');
        label.innerHTML = row.label_html;
        raw.textContent = row.raw_name;
        item.append(label, raw);
        return item;
    }));
}
scroller.addEventListener('scroll', renderSpecies, { passive: true });
input('search').oninput = () => {
    const text = input('search').value.toLowerCase();
    selected = data.species.filter(row => row.raw_name.toLowerCase().includes(text) || row.label.toLowerCase().includes(text));
    if (text && page !== 'species' && !composing)
        pageTo('species');
    scroller.scrollTop = 0;
    renderSpecies();
};
function option(log, light, interactive) {
    const fg = light ? '#182636' : '#eef3fc', bg = light ? '#fcfdff' : '#202631';
    const colors = light ? ['#155a9e', '#8a4420'] : ['#8bc4ff', '#ffc18e'];
    let gaps = 0;
    const series = [1, 2].map((col, i) => ({
        name: ['T (K)', 'X_OH (-)'][i], type: 'line', yAxisIndex: i, showSymbol: false, connectNulls: false,
        lineStyle: { type: i === 0 ? 'solid' : 'dashed', width: 2, color: colors[i] }, itemStyle: { color: colors[i] },
        data: data.sweep.map(p => {
            const value = p[col];
            if (log && value <= 0) {
                gaps++;
                return [p[0], null];
            }
            return [p[0], value];
        }),
    }));
    el('gaps').textContent = log ? gaps + ' nonpositive points omitted' : 'Linear axes';
    return {
        animation: false, backgroundColor: bg, textStyle: { color: fg, fontFamily: 'Segoe UI, sans-serif' },
        graphic: [{ type: 'text', left: 'center', top: 52, style: { text: 'SAMPLE', fill: fg, font: 'bold 17px sans-serif' } }],
        legend: { top: 12, textStyle: { color: fg } },
        grid: { left: 100, right: 112, top: 97, bottom: 66 },
        tooltip: interactive ? { trigger: 'axis', axisPointer: { type: 'cross' }, renderMode: 'richText',
            formatter: (parts) => {
                const i = Math.round(Number(parts[0]?.axisValue));
                const point = data.sweep[i];
                if (!point)
                    return '';
                const text = 'Point ' + i + '  |  T ' + point[1].toPrecision(10) + ' K  |  X_OH ' + point[2].toExponential(8);
                el('cursor').textContent = text;
                return text;
            } } : undefined,
        xAxis: { type: 'value', min: 0, max: 999, name: 'Point', nameLocation: 'middle', nameGap: 32, axisLabel: { color: fg } },
        yAxis: [{ name: 'T (K)', min: log ? 100 : 500, max: log ? 10000 : 2250 }, { name: 'X_OH (-)', min: log ? 1e-9 : -0.000025, max: log ? 0.01 : 0.002 }].map((axis, i) => ({ ...axis, type: log ? 'log' : 'value', axisLine: { show: true, lineStyle: { color: colors[i] } },
            axisLabel: { color: fg, formatter: (v) => i === 1 || log ? v.toExponential(0) : String(v) } })),
        series,
    };
}
function draw() {
    if (page !== 'sweep')
        return;
    chart ??= echarts.init(el('chart'), undefined, { renderer: 'canvas' });
    chart.setOption(option(input('log').checked, document.documentElement.classList.contains('light'), true), true);
    chart.resize();
}
input('log').onchange = draw;
new ResizeObserver(() => { if (page === 'sweep')
    chart?.resize(); }).observe(el('chart'));
async function exportChart(kind) {
    const opts = option(input('log').checked, true, false);
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;left:-4000px;top:0;width:1200px;height:800px';
    if (kind === 'png')
        document.body.append(host);
    const instance = echarts.init(kind === 'svg' ? null : host, undefined, { renderer: kind === 'svg' ? 'svg' : 'canvas', ssr: kind === 'svg', width: 1200, height: 800, devicePixelRatio: 1 });
    try {
        instance.setOption(opts);
        const content = kind === 'svg' ? instance.renderToSVGString() :
            instance.getDataURL({ type: 'png', pixelRatio: 2 }).split(',')[1];
        return await save(kind, content);
    }
    finally {
        instance.dispose();
        host.remove();
    }
}
for (const kind of ['svg', 'png']) {
    el(kind).onclick = async () => {
        try {
            status('Exported ' + await exportChart(kind));
        }
        catch (error) {
            status(String(error));
        }
    };
}
function nextFrame() { return new Promise(requestAnimationFrame); }
invalidate();
status('Ready');
const appearance = globalThis.w2Appearance;
if (appearance?.mica)
    document.body.classList.add('mica');
if (appearance?.light)
    el('theme').click();
if (data.evidence || data.bench) {
    await nextFrame();
    await nextFrame();
    const ready = performance.now();
    const first = await calculate();
    if (data.evidence) {
        // Exercise keyboard routing through the same listener used during normal operation.
        input('temp').value = '3600';
        input('temp').dispatchEvent(new Event('input'));
        input('temp').focus();
        input('temp').dispatchEvent(new KeyboardEvent('keydown', { key: 'F10', bubbles: true }));
        const deadline = performance.now() + 5000;
        while (busy && performance.now() < deadline)
            await nextFrame();
        const keyed = result;
        el('paste').click();
        const pasteText = el('paste-text');
        pasteText.value = 'H2\t3\nO2\t-1';
        el('validate').click();
        const invalidDisabled = el('apply').disabled;
        pasteText.value = 'H2\t3\nO2\t0.5';
        el('validate').click();
        const previewBefore = fields.map(field => field.value);
        el('apply').click();
        const pasteApplied = fields.map(field => field.value);
        el('undo').click();
        const pasteUndone = fields.map(field => field.value);
        input('temp').value = '1800';
        invalidate();
        await calculate();
        pageTo('species');
        const top = virtual.textContent;
        const labels = Array.from(virtual.querySelectorAll("sub,sup,code")).slice(0, 30).map(node => [node.tagName, node.textContent]);
        scroller.scrollTop = 9600;
        renderSpecies();
        const deep = virtual.textContent, mounted = virtual.children.length;
        pageTo('sweep');
        input('log').checked = true;
        draw();
        chart?.dispatchAction({ type: 'showTip', seriesIndex: 0, dataIndex: 349 });
        const cursor = el('cursor').textContent;
        const paths = await Promise.all([exportChart('svg'), exportChart('png')]);
        pageTo('equilibrium');
        await save('gui', JSON.stringify({ ready_ms: ready, inner: [innerWidth, innerHeight], dpr: devicePixelRatio,
            first, keyed, top, deep, labels, mounted, cursor, paths, invalidDisabled, previewBefore, pasteApplied, pasteUndone }));
    }
    if (data.bench) {
        pageTo('species');
        const rounds = [];
        for (let run = 0; run < 3; run++) {
            let prev = await nextFrame(), start = prev, nextSolve = start;
            const frames = [];
            while (prev - start < 30000) {
                if (prev >= nextSolve) {
                    void calculate();
                    nextSolve = prev + 250;
                }
                const span = scroller.scrollHeight - scroller.clientHeight;
                const travel = ((prev - start) * 1.1) % (2 * span);
                scroller.scrollTop = span - Math.abs(span - travel);
                renderSpecies();
                const now = await nextFrame();
                frames.push(now - prev);
                prev = now;
            }
            rounds.push(frames);
        }
        await save('frames', JSON.stringify({ dpr: devicePixelRatio, viewport: [innerWidth, innerHeight], rounds,
            method: 'requestAnimationFrame interval; scripted scroll; TP every 250 ms' }));
    }
}
