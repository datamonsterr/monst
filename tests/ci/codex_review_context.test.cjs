const assert = require('node:assert/strict');
const { after, beforeEach, test } = require('node:test');

const { resolve, publish } = require('../../.github/codex/review-context.cjs');

const repo = { owner: 'example', repo: 'monst' };
const reviewed = {
  number: 27,
  headSha: 'a'.repeat(40),
  headRef: 'feature/review',
  baseSha: 'b'.repeat(40),
  baseRef: 'main',
  repositoryId: 123456789,
};
const pullArgs = { ...repo, pull_number: reviewed.number };
const approval = { summary: 'Verified', verdict: 'approve', findings: [] };
const wrongSha = 'c'.repeat(40);
const otherRepo = { id: 42 };
const originalRepositoryId = process.env.GITHUB_REPOSITORY_ID;

beforeEach(() => {
  process.env.GITHUB_REPOSITORY_ID = String(reviewed.repositoryId);
});

after(() => {
  if (originalRepositoryId === undefined) delete process.env.GITHUB_REPOSITORY_ID;
  else process.env.GITHUB_REPOSITORY_ID = originalRepositoryId;
});

function currentPull(changes = {}) {
  return {
    number: reviewed.number,
    state: 'open',
    draft: false,
    head: { sha: reviewed.headSha, ref: reviewed.headRef, repo: { id: reviewed.repositoryId } },
    base: { sha: reviewed.baseSha, ref: reviewed.baseRef, repo: { id: reviewed.repositoryId } },
    ...changes,
  };
}

function fixture({ pulls = [currentPull()], files = [], checks = [], reviewError } = {}) {
  const { number, head, base } = currentPull();
  const context = {
    eventName: 'workflow_run',
    repo,
    payload: {
      action: 'completed',
      repository: { id: reviewed.repositoryId },
      workflow_run: {
        status: 'completed',
        conclusion: 'success',
        path: '.github/workflows/ci.yml',
        event: 'pull_request',
        repository: { id: reviewed.repositoryId },
        head_repository: { id: reviewed.repositoryId },
        head_sha: reviewed.headSha,
        head_branch: reviewed.headRef,
        pull_requests: [{ number, head, base, url: 'ignored association field' }],
      },
    },
  };
  const calls = [];
  const failures = [];
  const core = { notice() {}, setFailed(message) { failures.push(message); } };
  const rest = {
    pulls: {
      async get(args) {
        calls.push(['get', args]);
        assert.notEqual(pulls.length, 0, 'unexpected pull request lookup');
        return { data: pulls.shift() };
      },
      async createReview(args) {
        calls.push(['createReview', args]);
        if (reviewError) await reviewError(args);
      },
      listFiles() { assert.fail('listFiles should be paginated'); },
    },
    checks: { listForRef() { assert.fail('listForRef should be paginated'); } },
  };
  const github = {
    rest,
    async paginate(method, args) {
      if (method === rest.pulls.listFiles) {
        calls.push(['listFiles', args]);
        return files;
      }
      assert.equal(method, rest.checks.listForRef);
      calls.push(['listForRef', args]);
      return checks;
    },
  };
  return { github, context, core, calls, failures };
}

function expectedReview(event, body = '### Codex acceptance review\n\nVerified') {
  return ['createReview', { ...pullArgs, body, commit_id: reviewed.headSha, event }];
}

function publishReview(input, overrides = {}) {
  return publish({ ...input, reviewed, result: approval, allowApproval: true, ...overrides });
}

const checkedPull = ['get', pullArgs];
const listedFiles = ['listFiles', pullArgs];
const listedChecks = ['listForRef', { ...repo, ref: reviewed.headSha, filter: 'latest' }];

test('resolve returns only the exact same-repository event association after a fresh lookup', async () => {
  const input = fixture();
  assert.deepEqual(await resolve(input), reviewed);
  assert.deepEqual(input.calls, [checkedPull]);
});

const rejectedEvents = [
  ['different outer event', context => { context.eventName = 'pull_request'; }],
  ['different delivery action', context => { context.payload.action = 'requested'; }],
  ['incomplete run', (_, run) => { run.status = 'in_progress'; }],
  ['unsuccessful run', (_, run) => { run.conclusion = 'failure'; }],
  ['other workflow', (_, run) => { run.path = '.github/workflows/another.yml'; }],
  ['other run event', (_, run) => { run.event = 'push'; }],
  ['different runner repository', () => { process.env.GITHUB_REPOSITORY_ID = '42'; }],
  ['missing runner repository', () => { delete process.env.GITHUB_REPOSITORY_ID; }],
  ['different run repository', (_, run) => { run.repository = otherRepo; }],
  ['different run head repository', (_, run) => { run.head_repository = otherRepo; }],
  ['missing associations', (_, run) => { delete run.pull_requests; }],
  ['empty associations', (_, run) => { run.pull_requests = []; }],
  ['ambiguous associations', (_, run, pr) => { run.pull_requests.push({ ...pr, number: 28 }); }],
  ['missing association head', (_, __, pr) => { delete pr.head; }],
  ['divergent head ref', (_, run) => { run.head_branch = 'other'; }],
  ['divergent head SHA', (_, run) => { run.head_sha = wrongSha; }],
  ['fork association head', (_, __, pr) => { pr.head.repo = otherRepo; }],
  ['other association base repository', (_, __, pr) => { pr.base.repo = otherRepo; }],
  ['short head SHA', (_, run, pr) => { run.head_sha = pr.head.sha = 'a'.repeat(39); }],
  ['non-hex base SHA', (_, __, pr) => { pr.base.sha = 'z'.repeat(40); }],
  ['missing base SHA', (_, __, pr) => { delete pr.base.sha; }],
  ['empty base ref', (_, __, pr) => { pr.base.ref = ''; }],
  ['blank head ref', (_, run, pr) => { run.head_branch = pr.head.ref = ' '; }],
  ['string PR number', (_, __, pr) => { pr.number = '27'; }],
  ['nonpositive PR number', (_, __, pr) => { pr.number = 0; }],
  ['fractional PR number', (_, __, pr) => { pr.number = 27.1; }],
];

for (const [condition, change] of rejectedEvents) {
  test(`resolve skips ${condition} before any API call`, async () => {
    const input = fixture();
    const run = input.context.payload.workflow_run;
    change(input.context, run, run.pull_requests[0]);
    assert.equal(await resolve(input), undefined);
    assert.deepEqual(input.calls, []);
  });
}

const stalePulls = [
  ['different number', currentPull({ number: 28 })],
  ['closed PR', currentPull({ state: 'closed' })],
  ['changed head SHA', currentPull({ head: { ...currentPull().head, sha: wrongSha } })],
  ['changed head ref', currentPull({ head: { ...currentPull().head, ref: 'other' } })],
  ['changed base SHA', currentPull({ base: { ...currentPull().base, sha: wrongSha } })],
  ['changed base ref', currentPull({ base: { ...currentPull().base, ref: 'other' } })],
  ['changed head repository', currentPull({ head: { ...currentPull().head, repo: otherRepo } })],
  ['changed base repository', currentPull({ base: { ...currentPull().base, repo: otherRepo } })],
];

for (const [condition, stale] of stalePulls) {
  test(`resolve and publish skip a ${condition} from the read API`, async () => {
    const resolving = fixture({ pulls: [stale] });
    assert.equal(await resolve(resolving), undefined);
    assert.deepEqual(resolving.calls, [checkedPull]);

    const publishing = fixture({ pulls: [stale] });
    await publishReview(publishing);
    assert.deepEqual(publishing.calls, [checkedPull]);
  });
}

test('publish skips invalid review coordinates and a mismatched repository', async () => {
  const input = fixture();
  for (const invalid of [undefined, { ...reviewed, number: '27' }, { ...reviewed, headSha: 'ab' },
    { ...reviewed, baseRef: '' }, { ...reviewed, repositoryId: 42 }]) {
    await publishReview(input, { reviewed: invalid });
  }
  assert.deepEqual(input.calls, []);
});

test('publish fails malformed results without issuing a review', async () => {
  const input = fixture();
  for (const invalid of [null, { ...approval, summary: 5 }, { ...approval, findings: {} },
    { ...approval, findings: [null] }, { ...approval, verdict: 'approve now' }]) {
    await publishReview(input, { result: invalid });
  }
  assert.deepEqual(input.calls, []);
  assert.equal(input.failures.length, 5);
});

test('publish preserves review formatting and scrubs mentions from every field', async () => {
  const input = fixture();
  const result = {
    verdict: 'approve',
    summary: 'Hi @user',
    findings: [{ criterion: '@criterion', location: '@path:42', observation: 'Ask @org/team' }],
  };
  await publishReview(input, { result });
  assert.deepEqual(input.calls, [checkedPull, expectedReview(
    'COMMENT', '### Codex acceptance review\n\nHi @\u200buser\n\n- @\u200bcriterion · @\u200bpath:42 — Ask @\u200borg/team',
  )]);
});

test('publish keeps the 24000-character limit on review bodies', async () => {
  const input = fixture();
  await publishReview(input, { allowApproval: false, result: { ...approval, summary: 'a'.repeat(30000) } });
  assert.equal(input.calls[1][1].body.length, 24000);
});

test('publish comments when approval is disabled, the model asks for a comment, or the PR is a draft', async () => {
  const disabled = fixture();
  await publishReview(disabled, { allowApproval: false });
  assert.deepEqual(disabled.calls, [checkedPull, expectedReview('COMMENT')]);

  const comment = fixture();
  await publishReview(comment, { result: { ...approval, verdict: 'comment' } });
  assert.deepEqual(comment.calls, [checkedPull, expectedReview('COMMENT')]);

  const draft = fixture({ pulls: [currentPull({ draft: true })] });
  await publishReview(draft);
  assert.deepEqual(draft.calls, [checkedPull, expectedReview('COMMENT')]);
});

test('publish refreshes after listing files even when no checks are required', async () => {
  const input = fixture({ pulls: [currentPull(), currentPull()], files: [{ filename: 'README.md' }] });
  await publishReview(input);
  assert.deepEqual(input.calls, [checkedPull, listedFiles, checkedPull, expectedReview('APPROVE')]);
});

const check = name => ({ name, conclusion: 'success', app: { slug: 'github-actions' } });

test('publish approves scoped changes only when all required GitHub Actions checks pass', async () => {
  for (const filename of ['crates/monst-ui/src/lib.rs', 'docs/screenshots/e2/view.png', 'tests/e2/test.ts', 'tests/e5/test.ts']) {
    const files = [{ filename }, { filename: 'apps/tauri/src/main.rs' }];
    const checks = [check('browser'), check('native-and-ui')];
    const input = fixture({ files, checks, pulls: [currentPull(), currentPull()] });
    await publishReview(input);
    assert.deepEqual(input.calls, [checkedPull, listedFiles, listedChecks, checkedPull, expectedReview('APPROVE')]);
  }
});

test('publish comments with failed, missing, or other-app checks after a fresh read', async () => {
  const files = [{ filename: 'crates/monst-ui/src/lib.rs' }, { filename: 'apps/tauri/src/main.rs' }];
  for (const checks of [[check('browser')],
    [check('native-and-ui'), { ...check('browser'), conclusion: 'failure' }],
    [check('browser'), { ...check('native-and-ui'), app: { slug: 'other-app' } }]]) {
    const input = fixture({ files, checks, pulls: [currentPull(), currentPull()] });
    await publishReview(input);
    assert.deepEqual(input.calls, [checkedPull, listedFiles, listedChecks, checkedPull, expectedReview('COMMENT')]);
  }
});

test('publish skips an approval or comment when the PR changes during checks', async () => {
  const files = [{ filename: 'docs/screenshots/e2/view.png' }];
  for (const [, stale] of stalePulls) {
    for (const checks of [[check('browser')], []]) {
      const input = fixture({ files, checks, pulls: [currentPull(), stale] });
      await publishReview(input);
      assert.deepEqual(input.calls, [checkedPull, listedFiles, listedChecks, checkedPull]);
    }
  }
});

test('publish downgrades to a comment when the refreshed PR becomes a draft', async () => {
  const input = fixture({ pulls: [currentPull(), currentPull({ draft: true })] });
  await publishReview(input);
  assert.deepEqual(input.calls, [checkedPull, listedFiles, checkedPull, expectedReview('COMMENT')]);
});

function deniedApproval({ event }) {
  if (event === 'APPROVE') throw Object.assign(new Error('denied'), { status: 403 });
}

test('publish refreshes before the comment fallback for a rejected approval', async () => {
  const input = fixture({ pulls: [currentPull(), currentPull(), currentPull()], reviewError: deniedApproval });
  await publishReview(input);
  assert.deepEqual(input.calls, [
    checkedPull, listedFiles, checkedPull, expectedReview('APPROVE'), checkedPull, expectedReview('COMMENT'),
  ]);
});

test('publish skips the 403 fallback if the reviewed revision changed', async () => {
  for (const [, stale] of stalePulls) {
    const input = fixture({ pulls: [currentPull(), currentPull(), stale], reviewError: deniedApproval });
    await publishReview(input);
    assert.deepEqual(input.calls, [checkedPull, listedFiles, checkedPull, expectedReview('APPROVE'), checkedPull]);
  }
});

test('publish propagates other approval errors and comment errors', async () => {
  for (const [allowApproval, status] of [[true, 422], [false, 403]]) {
    const error = Object.assign(new Error('unexpected API response'), { status });
    const input = fixture({ pulls: [currentPull(), currentPull()], reviewError() { throw error; } });
    await assert.rejects(publishReview(input, { allowApproval }), error);
    assert.deepEqual(input.calls, allowApproval
      ? [checkedPull, listedFiles, checkedPull, expectedReview('APPROVE')]
      : [checkedPull, expectedReview('COMMENT')]);
  }
});
