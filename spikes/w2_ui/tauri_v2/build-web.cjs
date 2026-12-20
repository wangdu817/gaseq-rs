const { copyFileSync } = require('node:fs');
for (const name of ['dist/echarts.min.js', 'LICENSE', 'NOTICE']) {
  copyFileSync('node_modules/echarts/' + name, 'web/' + name.split('/').at(-1));
}
