import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, readdirSync, rmSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';

// Exercise the real runner with an external public checker and a deterministic
// fake CLI. No model/server is needed; final scoring remains a separate process.
test('held-out acceptance executes, cleans manifests and redacts task details', () => {
  const root = mkdtempSync(join(tmpdir(), "outrein-heldout-'test-"));
  try {
    const tasks = join(root, 'private tasks'), task = join(tasks, 'secret-rubric');
    mkdirSync(join(task, 'fixture'), {recursive:true});
    mkdirSync(join(task, 'solution'));
    writeFileSync(join(task, 'task.json'), JSON.stringify({prompt:'PRIVATE_PROMPT', maxSteps:3, timeoutSecs:5}));
    writeFileSync(join(task, 'solution', 'done.txt'), 'ok');
    writeFileSync(join(task, 'check.mjs'), `import {existsSync} from 'node:fs'; import {join} from 'node:path'; process.exit(existsSync(join(process.argv[2], 'done.txt')) ? 0 : 1);`);
    writeFileSync(join(task, 'acceptance.mjs'), `
      import {readFileSync,writeFileSync,existsSync} from 'node:fs';
      import {join} from 'node:path';
      if(process.argv[2]==='--prepare') {
        writeFileSync(process.argv[4],JSON.stringify({workspace:process.argv[3]}));
        writeFileSync(join(import.meta.dirname,'last-manifest.txt'),process.argv[4]);
      } else {
        const m=JSON.parse(readFileSync(process.argv[2]));
        const ok=existsSync(join(m.workspace,'done.txt'));
        console.log('PRIVATE_CHECK_OUTPUT'); process.exit(ok?0:1);
      }
    `);
    const bin = join(root,'fake-cli.mjs');
    writeFileSync(bin, `#!/usr/bin/env node
      import {writeFileSync} from 'node:fs'; import {join} from 'node:path'; import {spawnSync} from 'node:child_process';
      const args=process.argv.slice(2), at=k=>args[args.indexOf(k)+1];
      writeFileSync(join(at('-w'),'done.txt'),'ok');
      const command=at('--check');
      const result=spawnSync('/bin/sh',['-c',command],{encoding:'utf8'});
      console.log(JSON.stringify({type:'result',ok:true,gate:{passed:result.status===0,reason:command},result:{answer:'PRIVATE_ANSWER',completion:{execution:'finished',reason:null,verification:{status:result.status===0?'passed':'failed',command}}}}));
      process.exit(result.status===0?0:3);
    `,{mode:0o700});
    const out=join(root,'results');
    const common=['bench/run.mjs','--task','no-visible-task','--held-out',tasks,'--acceptance-checks'];
    const self=spawnSync(process.execPath,[...common,'--self-test'],{encoding:'utf8'});
    assert.equal(self.status,0,self.stderr+self.stdout);
    const run=spawnSync(process.execPath,[...common,'--bin',bin,'--model','omlx::fake','--out',out],{encoding:'utf8'});
    assert.equal(run.status,0,run.stderr);
    const raw=readFileSync(join(out,'results.json'),'utf8');
    const report=JSON.parse(raw), row=report.results[0];
    assert.equal(row.pass,true);
    assert.equal(row.completion.verification.command,'(held out)');
    assert.equal(row.answer,undefined);
    assert.equal(row.conversationId,undefined);
    assert.deepEqual(readdirSync(join(out,'logs')),[]);
    for(const secret of ['PRIVATE_ANSWER','PRIVATE_CHECK_OUTPUT','PRIVATE_PROMPT','secret-rubric']) {
      assert.equal(raw.includes(secret),false);
      assert.equal(readFileSync(join(out,'results.md'),'utf8').includes(secret),false);
    }
    assert.equal(existsSync(readFileSync(join(task,'last-manifest.txt'),'utf8')),false);
    rmSync(join(task,'acceptance.mjs'));
    const missing=spawnSync(process.execPath,[...common,'--bin','/does-not-exist','--model','fake','--out',join(root,'rejected')],{encoding:'utf8'});
    assert.notEqual(missing.status,0);
    assert.match(missing.stderr,/public acceptance.mjs/);
    assert.equal(existsSync(join(root,'rejected')),false);
  } finally { rmSync(root,{recursive:true,force:true}); }
});
