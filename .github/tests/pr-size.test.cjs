const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

const workflow = fs.readFileSync(path.join(__dirname, '../workflows/pr-size.yml'), 'utf8');
const script = workflow.split('          script: |\n')[1]
  .split('\n').map((line) => line.startsWith('            ') ? line.slice(12) : line).join('\n');
const runScript = new (Object.getPrototypeOf(async function () {}).constructor)(
  'github', 'context', 'core', script,
);
const marker = '<!-- pr-size-reminder -->';

async function run({ files = [], changedFiles = files.length, comments = [] } = {}) {
  const calls = [];
  const listFiles = () => {};
  const listComments = () => {};
  const github = {
    rest: {
      pulls: { get: async () => ({ data: { changed_files: changedFiles } }), listFiles },
      issues: {
        listComments,
        createComment: async (args) => calls.push(['create', args]),
        updateComment: async (args) => calls.push(['update', args]),
      },
    },
    paginate: async (method) => method === listFiles ? files : comments,
  };
  const warnings = [];
  await runScript(github, { repo: { owner: 'o', repo: 'r' }, issue: { number: 1 } }, {
    warning: (message) => warnings.push(message),
  });
  return { calls, warnings };
}

const file = (filename, additions, deletions = 0) => ({ filename, additions, deletions });
const botComment = (body) => ({ id: 7, body, user: { login: 'github-actions[bot]', type: 'Bot' } });

test('only warns above 400 counted lines, including docs and tests', async () => {
  assert.equal((await run({ files: [file('docs/a.md', 400)] })).calls.length, 0);
  const result = await run({ files: [file('docs/a.md', 300), file('test/a.js', 50, 51)] });
  assert.match(result.calls[0][1].body, /401 lines/);
});

test('excludes designated lockfiles and generated files', async () => {
  const result = await run({ files: [
    file('src/a.js', 400), file('x/Cargo.lock', 100),
    file('x/packages.lock.json', 100), file('x/a.generated.ts', 100), file('x/a.g.cs', 100),
  ] });
  assert.equal(result.calls.length, 0);
});

test('updates the bot comment when the size is reduced, ignoring a user marker', async () => {
  const result = await run({
    files: [file('a', 5)],
    comments: [
      { id: 2, body: marker, user: { login: 'someone', type: 'User' } },
      botComment(`${marker}\nold`),
    ],
  });
  assert.equal(result.calls[0][0], 'update');
  assert.equal(result.calls[0][1].comment_id, 7);
  assert.match(result.calls[0][1].body, /within the 400-line guideline/);
});

test('does not rewrite an unchanged comment', async () => {
  const first = await run({ files: [file('a', 401)] });
  const second = await run({ files: [file('a', 401)], comments: [botComment(first.calls[0][1].body)] });
  assert.equal(second.calls.length, 0);
});

test('reports when GitHub cannot list every changed file', async () => {
  const result = await run({ changedFiles: 3001 });
  assert.match(result.calls[0][1].body, /Unable to calculate/);
  assert.equal(result.warnings.length, 1);
});

test('fails rather than silently counting an incomplete file list', async () => {
  await assert.rejects(run({ files: [file('a', 1)], changedFiles: 2 }), /count differs/);
});
