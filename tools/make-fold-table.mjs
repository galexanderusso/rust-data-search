// Makes tests/fixtures/fold-table.json: a list of names, each with the form two comparisons bring it to.
//   node tools/make-fold-table.mjs
// The engine has to compare folder names exactly as Tresorit Files does, and account and mailbox names exactly as
// Mail Files does. Both connectors run on JavaScript, the engine on Rust, and the two keep their own tables of
// letters. So the comparisons are written here once more in JavaScript, FROM THE CODE AS READ (this project does
// not run the connectors' code), and their answers for a list of awkward names are recorded. The engine's own
// comparisons are then tested against that record, on the Mac and on Linux. Run again only when a connector
// changes its comparison; the record is kept under version history and Node is not needed to run the tests.
//   place: foldPlace in Tresorit Files, connector/server/lib/paths.js (read at version 1.5.1)
//   mail:  fold in Mail Files, connector/server/lib/store.js (read at version 1.0.0-rc.5)
import fs from 'node:fs';

function foldPlace(s) {
  let f = s.normalize('NFD');
  for (let i = 0; i < 4; i++) {
    const n = f.toUpperCase().toLowerCase().normalize('NFD');
    if (n === f) break;
    f = n;
  }
  return f.replace(/[\u0300-\u036f]/g, '').replace(/\u03c2/g, '\u03c3');
}
const foldMail = (s) => String(s ?? '').normalize('NFKD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

const names = [
  'Alder Works UK', 'alder works uk', 'ALDER WORKS UK', 'Alder Works UK/Vault', 'Alder Works UK/Vault/2026/Contract.pdf',
  'Personal/Secrets - old', 'Birch Labs/Research (B)', 'Travel #4', 'Strongbox',
  'Caf\u00e9', 'Cafe\u0301', 'CAF\u00c9', 'cafe', 'Or\u00e7amento', 'ORC\u0327AMENTO', 'orcamento', 'S\u00e3o Paulo', 'SA\u0303O PAULO',
  'A\u00e7\u00e3o', 'Informa\u00e7\u00f5es', 'Ma\u00f1ana', 'MAN\u0303ANA', 'Ni\u00f1o', 'Ping\u00fcino', 'coraz\u00f3n', '\u00c1rvore', '\u00d3culos',
  'Stra\u00dfe', 'STRASSE', 'Strasse', 'stra\u1e9ee', 'STRA\u1e9eE', 'Gro\u00dfe Stra\u00dfe/Geheim', 'Wei\u00df',
  '\ufb01le', 'file', 'FILE', 'o\ufb03ce', 'office', '\ufb02at', '\ufb06op', '\u017ft\u00e4dtisch', 'stadtisch',
  '\u03a3\u03af\u03c3\u03c5\u03c6\u03bf\u03c2', '\u03c3\u03af\u03c3\u03c5\u03c6\u03bf\u03c3', '\u03a3\u0399\u03a3\u03a5\u03a6\u039f\u03a3', '\u00b5m', '\u03bcm', '\u039cM',
  '\u0130stanbul', 'istanbul', 'I\u0307stanbul', 'ISTANBUL', '\u0131rmak', 'IRMAK', 'D\u017eungla', 'd\u017eungla', '\u01c5ungla',
  '\u00c5ngstr\u00f6m', '\u212bngstr\u00f6m', 'A\u030angstro\u0308m', '\u00c6ther', '\u00e6ther', '\u0152uvre', '\u0153uvre', '\u00d8rsted', '\u0141\u00f3d\u017a', '\u00deing',
  '\u0416\u0443\u0440\u043d\u0430\u043b', '\u0436\u0443\u0440\u043d\u0430\u043b', '\u0419\u043e\u0433\u0443\u0440\u0442', '\u0451\u043b\u043a\u0430', '\u6771\u4eac', '\ud55c\uae00', '\u05e9\u05dc\u05d5\u05dd', '\u0645\u0631\u062d\u0628\u0627',
  '\u2460 First', '\uff26\uff35\uff2c\uff2c width', '\u00bd price', 'x\u00b2', 'H\u2082O', '\u2126 ohm', '\u212a kelvin', 'K kelvin', 'k kelvin',
  'Report\u00a0final', 'Report final', ' leading space', 'trailing space ', 'two  spaces', 'tab\there',
  'a/b/c', 'a//b', 'A\\B', 'dot.name', '.hidden', 'name.', 'UPPER/lower/MiXeD',
  '\ud83d\ude42 notes', '\ud83d\udc68\u200d\ud83d\udc69\u200d\ud83d\udc67 family', '\ud801\udc00 deseret', '\ud801\udc28 deseret small',
  'Sent Messages', 'Caixa de Entrada', 'Itens Exclu\u00eddos', 'Lixo Eletr\u00f4nico', 'Entw\u00fcrfe', 'Gel\u00f6schte Elemente', 'Work/Archive/2019', 'Old Account',
  '', '/', '\u0301', 'a\u0300\u0301\u0302', '\u1e9b\u0323', '\u0390', '\u03b0', '\u0587', '\u1e96', '\u01f0', '\u0149', '\u1fb3', '\u1fbc', '\u1f88',
];
const table = names.map((name) => ({ name, place: foldPlace(name), mail: foldMail(name) }));
const out = new URL('../tests/fixtures/fold-table.json', import.meta.url);
// Written with every sign beyond plain ASCII as an escape, so that no editor and no tool can change a name by accident.
const json = JSON.stringify(table, null, 1).replace(/[\u0080-\uffff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
fs.writeFileSync(out, json + '\n');
console.log(`${table.length} names written to tests/fixtures/fold-table.json (Node ${process.version}, Unicode ${process.versions.unicode})`);
