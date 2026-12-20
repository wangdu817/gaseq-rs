const escapes = { '\\': '\\', 't': '\t', 'r': '\r', 'n': '\n' };
const numeric = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;
export function number(text) {
    const token = text.trim();
    const value = Number(token);
    if (!numeric.test(token) || !Number.isFinite(value))
        throw Error('Expected a finite decimal: ' + text);
    return value;
}
export function encode(rows) {
    return 'raw_name\tamount_kmol\r\n' + rows.map(([id, amount]) => {
        const escaped = id.replace(/[\\\t\r\n]/g, c => ({ '\\': '\\\\', '\t': '\\t', '\r': '\\r', '\n': '\\n' }[c]));
        return (/^[=+@-]/.test(id) ? '\\s' : '') + escaped + '\t' +
            (Object.is(amount, -0) ? '-0' : amount.toString()) + '\r\n';
    }).join('');
}
export function decode(text) {
    const lines = text.split(/\r?\n/);
    if (lines.at(-1) === '')
        lines.pop();
    if (lines[0] === 'raw_name\tamount_kmol')
        lines.shift();
    if (!lines.length)
        throw Error('Paste at least one row');
    const names = new Set();
    return lines.map((line, i) => {
        const cells = line.split('\t');
        if (cells.length !== 2)
            throw Error('Expected two columns at row ' + (i + 1));
        const id = cells[0].replace(/^\\s/, '').replace(/\\(.|$)/g, (_, key) => {
            if (!Object.hasOwn(escapes, key))
                throw Error('Invalid TSV name escape');
            return escapes[key];
        });
        if (!id.trim() || names.has(id))
            throw Error('Empty or duplicate ID: ' + id);
        names.add(id);
        return [id, number(cells[1])];
    });
}
export function preview(text, ids, original) {
    const result = [...original];
    for (const [id, value] of decode(text)) {
        const index = ids.indexOf(id);
        if (index < 0 || value < 0)
            throw Error('Expected known TP species and nonnegative amount: ' + id);
        result[index] = value;
    }
    const total = result.reduce((a, b) => a + b, 0);
    if (!(total > 0 && Number.isFinite(total)))
        throw Error('Expected finite positive total');
    return result;
}
