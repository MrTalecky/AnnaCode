const fs = require('node:fs');
const path = require('node:path');
const project = process.argv[2];
const ts = require(path.join(project, 'node_modules', 'annacode-typescript-parser'));
const code = fs.readFileSync(path.join(project, 'src', 'App.tsx'), 'utf8');
const source = ts.createSourceFile('App.tsx', code, ts.ScriptTarget.ESNext, true, ts.ScriptKind.TSX);
const allowed = /^(?:react|lucide-react|@\/components\/ui\/[a-z][a-z0-9-]*|@\/lib\/utils)$/;

function reject(message) {
  console.error(message);
  process.exit(1);
}

if (source.parseDiagnostics.length) {
  reject(ts.flattenDiagnosticMessageText(source.parseDiagnostics[0].messageText, '\n'));
}
if (source.pragmas.has('jsximportsource') || source.pragmas.has('jsxruntime')) {
  reject('Use the React runtime configured by the builder.');
}
if (source.referencedFiles.length || source.typeReferenceDirectives.length || source.libReferenceDirectives.length) {
  reject('Triple-slash references are unavailable in chat apps.');
}

function inspect(node) {
  if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier
      && (!ts.isStringLiteral(node.moduleSpecifier) || !allowed.test(node.moduleSpecifier.text))) {
    reject('Import React, lucide-react, or one of the bundled shadcn components.');
  }
  if (ts.isImportEqualsDeclaration(node) || ts.isImportTypeNode(node)
      || ts.isMetaProperty(node) || node.kind === ts.SyntaxKind.ImportKeyword && ts.isCallExpression(node.parent)
      || ts.isIdentifier(node) && ['require', 'Worker', 'SharedWorker', 'serviceWorker', 'URL'].includes(node.text)) {
    reject('Use static imports and local UI state. Dynamic modules and external workers are unavailable.');
  }
  ts.forEachChild(node, inspect);
}

inspect(source);
