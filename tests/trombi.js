// Fabrique tests/trombi.pdf et tests/trombi.txt : imitation d'un trombinoscope Pronote
// imprimé depuis le navigateur, avec des élèves inventés. Usage : node tests/trombi.js
const { chromium } = require('playwright'), fs = require('fs');
const names = ['ARNAUD Léa', 'BEN-YOUSSEF Ibrahim', 'CARON Zoé', 'DA SILVA Tom', 'ÉTIENNE Anaïs', 'FONTAINEBLEAUX Théo',
  'GUÉRIN Marie-Emmanuelle', 'HAMEL Noé', 'IBANEZ Inès', 'JACQUET-DUMOULIN Jean-Sébastien-Alexandre', 'KONÉ Awa', 'LE GOFF Loïc', 'MERCIER Lou'];
const classes = { '3Z': names, '3Y': names.map(n => n.split(' ').slice(-1)[0].toUpperCase() + ' Sacha').concat(Array.from({ length: 24 }, (_, i) => 'NOM' + String.fromCharCode(65 + i) + ' Camille')) };
(async () => {
  let k = 0, html = '';
  for (const [c, list] of Object.entries(classes)) {
    html += `<h1>Trombinoscope</h1><h2>Classe : ${c}</h2><div class=g>`;
    list.forEach((n, i) => {
      k++;
      // i == 3 : pas d'image du tout ; i == 5 ou 8 : silhouette commune.
      const kind = i == 3 ? 'none' : (i == 5 || i == 8) ? 'same' : 'own';
      html += `<div class=c><div class=p>${kind == 'none' ? '' : `<img data-k=${kind == 'same' ? 'same' : k}>`}</div><div class=n data-r=${kind == 'own' ? k : -1} data-c=${c}>${n}</div></div>`;
    });
    html += '</div>';
  }
  const b = await chromium.launch(), p = await b.newPage();
  await p.setContent(`<style>body{margin:0;font:11px DejaVu Sans}h1{font-size:13px;text-align:center;margin:0}h2{font-size:11px;text-align:center;margin:2px}
    .g{display:grid;grid-template-columns:repeat(5,120px)}.c{height:150px;break-inside:avoid}.p{height:101px}img{width:73px;display:block}
    .n{width:112px;line-height:13px;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical}</style>${html}`);
  await p.evaluate(async () => {
    for (const im of document.images) {
      const c = document.createElement('canvas'); c.width = 228; c.height = 315; const x = c.getContext('2d'), k = +im.dataset.k;
      x.fillStyle = im.dataset.k == 'same' ? '#ccc' : `rgb(${k * 37 % 256},${k * 91 % 256},${k * 151 % 256})`;
      x.fillRect(0, 0, 228, 315); im.src = c.toDataURL('image/png'); await im.decode();
    }
  });
  await p.pdf({ path: __dirname + '/trombi.pdf', format: 'A4', margin: { top: '12mm', left: '12mm', bottom: '12mm' }, displayHeaderFooter: true });
  const cells = await p.$$eval('.n', e => e.map(x => [x.textContent, x.dataset.c, x.dataset.r].join(';')));
  // Chrome coupe ces noms à la deuxième ligne : on note ce qui est réellement imprimé.
  fs.writeFileSync(__dirname + '/trombi.txt', cells.map(l => l.replace('Jean-Sébastien-Alexandre', 'Jean-Sébastien-…').replace('MARIE-EMMANUELLE Sacha', 'MARIE-EMMANUELLE…')).join('\n') + '\n');
  await b.close();
})();
