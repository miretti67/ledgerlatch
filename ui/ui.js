const $ = (id) => document.getElementById(id);
const hex = (bytes) =>
  [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
const normEnum = (v) =>
  Array.isArray(v) ? v[0] : v && typeof v === "object" && "tag" in v ? v.tag : v;
// Everything interpolated into innerHTML below is RPC- or user-supplied; escape it.
const esc = (v) =>
  String(v).replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
const DEMO_CONTRACT = "CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC";
const NATIVE_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const MAX_ENTRIES = 10000; // refuse absurd counts instead of hanging the tab
const KIND_BYTES = { Checkpoint: 0, Proof: 1, Dispute: 2, Resolution: 3, Timeout: 4 };
const fmtAmount = (raw) => {
  // exact 7-decimal formatting via BigInt, no float loss
  const v = BigInt(raw),
    sign = v < 0n ? "-" : "",
    a = v < 0n ? -v : v;
  return `${sign}${a / 10000000n}.${String(a % 10000000n).padStart(7, "0")}`;
};
const fmtTime = (ts) => {
  const d = new Date(Number(ts) * 1000);
  return Number.isNaN(d.getTime()) ? `unix ${ts}` : d.toISOString();
};
// Option<T> via scValToNative: value, or null/undefined when None.
const optVal = (v) => (v === null || v === undefined ? null : v);
const latchLetter = (i) => (i < 26 ? String.fromCharCode(65 + i) : "#" + i);
const tokenUnit = (t) => (String(t) === NATIVE_SAC ? "XLM" : "token units");

async function sha256Hex(buf) {
  const digest = await crypto.subtle.digest("SHA-256", buf);
  return hex(digest);
}
async function sha256Text(text) {
  return sha256Hex(new TextEncoder().encode(text));
}

function paymentAmount(amount, token) {
  const units = fmtAmount(amount).replace(/\.?0+$/, "");
  return (
    esc(units) +
    " " +
    esc(tokenUnit(token)) +
    (String(token) === NATIVE_SAC ? `<span class="estimate-note" data-xlm="${units}"></span>` : "")
  );
}

function previewQuote() {
  const value = $("c-amount").value.trim();
  const show = $("c-token").value.trim() === NATIVE_SAC && /^\d{1,12}(?:\.\d{1,7})?$/.test(value);
  $("preview-rate").hidden = !show;
  if (show) $("preview-estimate").dataset.xlm = value;
  else {
    delete $("preview-estimate").dataset.xlm;
    $("preview-estimate").textContent = "";
  }
  showEstimate();
}
$("c-token").addEventListener("input", previewQuote);
$("c-amount").addEventListener("input", previewQuote);
previewQuote();

async function verify() {
  const out = $("out");
  const btn = $("verify");
  btn.disabled = true;
  document.querySelectorAll("#settings input").forEach((input) => (input.disabled = true));
  out.innerHTML = "<p class='muted'>Checking payments and receipts on Stellar testnet…</p>";
  try {
    const server = new StellarSdk.rpc.Server($("rpc").value.trim());
    const contractId = $("contract").value.trim();
    const source = $("source").value.trim();
    const u64 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "u64" });

    if (!/^C[A-Z2-7]{55}$/.test(contractId))
      throw new Error("contract ID must be a 56-char C… strkey");
    if (!/^G[A-Z2-7]{55}$/.test(source))
      throw new Error("source must be a 56-char G… account strkey");
    const account = await readWithRetry(() => server.getAccount(source));
    const latchCountBig = BigInt(await readContract(server, contractId, account, "latch_count"));
    const receiptCountBig = BigInt(
      await readContract(server, contractId, account, "receipt_count"),
    );
    if (latchCountBig > MAX_ENTRIES || receiptCountBig > MAX_ENTRIES)
      throw new Error(
        `counts too large to verify in-browser (latches=${latchCountBig}, receipts=${receiptCountBig}, cap ${MAX_ENTRIES})`,
      );
    const latchCount = Number(latchCountBig);
    const receiptCount = Number(receiptCountBig);
    const head = hex(await readContract(server, contractId, account, "head_hash"));

    const latches = [];
    for (let i = 0; i < latchCount; i++) {
      try {
        latches.push(await readContract(server, contractId, account, "get_latch", u64(i)));
      } catch (e) {
        throw new Error(`get_latch(${i}) failed: ${e.message}`);
      }
    }
    const receipts = [];
    for (let i = 0; i < receiptCount; i++) {
      try {
        receipts.push(await readContract(server, contractId, account, "get_receipt", u64(i)));
      } catch (e) {
        throw new Error(`get_receipt(${i}) failed: ${e.message}`);
      }
    }

    const problems = [];
    let prev = "00".repeat(32);
    const rows = [];
    const chainNodes = [];
    for (let pos = 0; pos < receipts.length; pos++) {
      const r = receipts[pos];
      if (!r) {
        problems.push(`receipt ${pos}: Unavailable or archived entry`);
        continue;
      }
      if (BigInt(r.index) !== BigInt(pos))
        problems.push(`receipt at position ${pos} claims index ${r.index}`);
      if (BigInt(r.latch_id) >= latchCountBig)
        problems.push(`receipt ${pos}: latch_id ${r.latch_id} out of range`);
      const kind = normEnum(r.kind);
      if (!(kind in KIND_BYTES))
        problems.push(`receipt ${pos}: unknown kind ${JSON.stringify(kind)}`);
      const milestoneIndex = optVal(r.milestone_index);
      const workerBps = optVal(r.worker_bps);
      if (kind === "Checkpoint" && milestoneIndex !== null)
        problems.push(`receipt ${pos}: checkpoint carries a milestone index`);
      if (
        (kind === "Proof" || kind === "Dispute" || kind === "Resolution" || kind === "Timeout") &&
        milestoneIndex === null
      )
        problems.push(`receipt ${pos}: ${kind} without a milestone index`);
      if (kind === "Resolution" && (workerBps === null || workerBps < 0 || workerBps > 10000))
        problems.push(`receipt ${pos}: resolution worker_bps ${workerBps} out of range`);
      if (
        kind === "Timeout" &&
        (workerBps !== 5000 || hex(r.hash) !== (await sha256Text("LedgerLatch/timeout/v1")))
      )
        problems.push(`receipt ${pos}: wrong timeout split or tag`);
      if (kind !== "Resolution" && kind !== "Timeout" && workerBps !== null)
        problems.push(`receipt ${pos}: non-resolution carries worker_bps`);
      const preimage = new Uint8Array(32 + 8 + 1 + 4 + 4 + 32 + 8);
      preimage.set(new Uint8Array(r.prev_hash), 0);
      const dv = new DataView(preimage.buffer);
      dv.setBigUint64(32, BigInt(r.latch_id));
      preimage[40] = KIND_BYTES[kind] ?? 0;
      dv.setUint32(41, milestoneIndex === null ? 0xffffffff : Number(milestoneIndex));
      dv.setUint32(45, workerBps === null ? 0xffffffff : Number(workerBps));
      preimage.set(new Uint8Array(r.hash), 49);
      dv.setBigUint64(81, BigInt(r.timestamp));
      const recomputed = await sha256Hex(preimage);
      const receiptHash = hex(r.receipt_hash);
      if (hex(r.prev_hash) !== prev)
        problems.push(`receipt ${r.index}: prev_hash does not link to previous receipt`);
      if (recomputed !== receiptHash) problems.push(`receipt ${r.index}: recomputed hash mismatch`);
      if (kind === "Proof" && milestoneIndex !== null) {
        const latch = latches[Number(r.latch_id)];
        const milestone = latch && latch.milestones[Number(milestoneIndex)];
        if (
          !milestone ||
          (await sha256Hex(new Uint8Array(r.hash))) !== hex(milestone.proof_commitment)
        )
          problems.push(
            `receipt ${r.index}: SHA-256(reveal) differs from latch ${r.latch_id} milestone ${milestoneIndex} commitment`,
          );
      }
      prev = receiptHash;
      chainNodes.push(`<div class="node"><div class="diamond ${esc(kind)}"></div>
        <div class="kind">${esc(receiptEvent(kind))}</div>
        <div class="who">Job ${esc(r.latch_id)} · #${pos}</div></div>`);
      rows.push(`<tr><td>${esc(r.index)}</td><td>${esc(r.latch_id)}</td><td>${kind === "Proof" && contractId === DEMO_CONTRACT ? `<a href="?receipt=${pos}">Proof ↗</a>` : esc(kind)}</td>
        <td>${milestoneIndex === null ? "—" : esc(milestoneIndex)}</td>
        <td>${workerBps === null ? "—" : esc(workerBps)}</td>
        <td><code>${hex(r.hash)}</code></td><td><code>${receiptHash}</code></td>
        <td>${esc(fmtTime(r.timestamp))}</td></tr>`);
    }
    if (prev !== head)
      problems.push(
        receiptCount === 0
          ? "head_hash != zero hash for empty chain"
          : "head_hash != last receipt_hash",
      );
    latches.forEach((l, i) => {
      if (!l) problems.push(`latch ${i}: Unavailable or archived entry`);
    });
    // For the recorded demo contract, also assert the advertised outcome,
    // not just chain integrity.
    if (contractId === DEMO_CONTRACT) {
      const mst = (li, mi) =>
        latches[li] && latches[li].milestones[mi] && normEnum(latches[li].milestones[mi].status);
      if (latchCount < 4 || receiptCount < 6)
        problems.push(
          `demo contract: expected at least 4 latches / 6 receipts, got ${latchCount}/${receiptCount}`,
        );
      if (mst(0, 0) !== "Released" || mst(0, 1) !== "Released")
        problems.push(
          `demo contract: latch A milestones expected Released/Released, got ${mst(0, 0)}/${mst(0, 1)}`,
        );
      if (mst(1, 0) !== "Refunded")
        problems.push(`demo contract: latch B expected Refunded, got ${mst(1, 0)}`);
      if (mst(2, 0) !== "Resolved")
        problems.push(`demo contract: latch C expected Resolved, got ${mst(2, 0)}`);
      const amounts = [[60000000n, 40000000n], [50000000n], [30000000n], [200000000n]];
      amounts.forEach((expected, i) => {
        const latch = latches[i];
        if (
          !latch ||
          String(latch.token) !== NATIVE_SAC ||
          latch.milestones.length !== expected.length ||
          expected.some((amount, j) => BigInt(latch.milestones[j].amount) !== amount)
        )
          problems.push(`demo latch ${i}: unexpected asset or amount`);
      });
      if (
        mst(3, 0) !== "Released" ||
        !latches[3]?.terms_hash ||
        hex(latches[3].terms_hash) !==
          "124f0b6fa3b0a9539521f919fe8967cb400389128eed4fdabe13b16aaa720b7e"
      )
        problems.push("Recorded agent job has unexpected terms or status.");
      const DEMO_HEAD = "40eac454ff1654164e3aad5bc0338cff5a73d638409c8e943474f407cffc889b";
      if (receipts[5] && hex(receipts[5].receipt_hash) !== DEMO_HEAD)
        problems.push("The sixth receipt differs from the recorded demo head.");
    }

    const requested = new URLSearchParams(location.search).get("receipt");
    let selected = null;
    let feature = "";
    if (requested !== null && !problems.length) {
      const proof = /^(0|[1-9][0-9]*)$/.test(requested) ? receipts[Number(requested)] : null;
      if (contractId !== DEMO_CONTRACT || !proof || normEnum(proof.kind) !== "Proof") {
        feature =
          '<div class="banner bad">This link does not identify a proof on the published contract.</div>';
      } else {
        const latch = latches[Number(proof.latch_id)];
        const milestone = latch.milestones[Number(proof.milestone_index)];
        const releases = {
          5: "25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f",
          1: "bb152e6a96bef7fabcd4f7ea8187325e2848049b911743fdf758aff766651226",
          2: "9fba312b6eb53caa8f46d0fd388b62ed71664849aedf1e22e85a942f01108ffd",
        };
        selected = hex(proof.hash);
        feature = `<article id="proof-link">
          <div class="eyebrow"><img src="assets/mark.svg?v=c6-release" width="26" alt="">Proof #${requested}　/　Job ${esc(proof.latch_id)} · Milestone ${esc(proof.milestone_index)}</div>
          <h3>${esc(paymentStatus(normEnum(milestone.status), milestone.deadline))}</h3>
          <div class="proof-value">${paymentAmount(milestone.amount, latch.token)}</div>
          <p>Proof matches agreement. Check the file you received separately on your device.</p>
          <details><summary>Proof details</summary><code>${selected}</code></details>
          <div class="links"><button id="compare" type="button">Check my file ↗</button>
          ${releases[requested] ? `<a href="https://stellar.expert/explorer/testnet/tx/${releases[requested]}">Release transaction ↗</a>` : ""}
          ${requested === "5" ? '<a href="../examples/agent/export.csv" download>Sample CSV ↓</a>' : ""}
          <button id="share-proof" type="button">Copy proof link</button></div></article>`;
      }
    }

    const latchCards = latches
      .map((l, i) => {
        if (!l)
          return `<div class="latch"><h3>Job ${i}</h3><p class="muted">Unavailable or archived</p></div>`;
        const total = l.milestones.reduce((acc, m) => acc + BigInt(m.amount), 0n);
        const arbiter = optVal(l.arbiter);
        const headline =
          l.milestones.length === 1
            ? normEnum(l.milestones[0].status)
            : l.milestones.every((m) => normEnum(m.status) === "Released")
              ? "Released"
              : "Milestones";
        const msRows = l.milestones
          .map((m, mi) => {
            const st = normEnum(m.status);
            return `<div class="ms">Milestone ${mi} · ${esc(paymentStatus(st, m.deadline))}
          <span>${paymentAmount(m.amount, l.token)}</span></div>
          <div class="meta">Deadline ${esc(fmtTime(m.deadline))}
          ${m.resolve_by == null ? "" : " · referee cutoff " + esc(fmtTime(m.resolve_by))}
          <br>Commitment <code>${esc(hex(m.proof_commitment))}</code></div>`;
          })
          .join("");
        const proofs =
          problems.length || contractId !== DEMO_CONTRACT
            ? []
            : receipts.filter((r) => Number(r.latch_id) === i && normEnum(r.kind) === "Proof");
        return `<article class="latch ${esc(headline)}">
        <div class="eyebrow">Job ${i} ${contractId === DEMO_CONTRACT && i < 4 ? " · Example " + esc(latchLetter(i)) : ""}</div>
        <h3>${esc(paymentStatus(headline, l.milestones[0]?.deadline))}</h3>
        <div class="total">${paymentAmount(total, l.token)}</div>
        ${proofs.map((r) => `<a class="proof-action" href="?receipt=${esc(r.index)}">View proof #${esc(r.index)} ↗</a>`).join("")}
        <details><summary>Payment details</summary>
        ${msRows}
        ${l.terms_hash ? `<div class="meta">Terms fingerprint <code>${hex(l.terms_hash)}</code></div>` : ""}
        <div class="meta">Payer <code>${esc(l.funder)}</code><br>
        Worker <code>${esc(l.worker)}</code><br>
        Referee ${arbiter === null ? "none" : `<code>${esc(arbiter)}</code>`} ·
        Checkpoints ${esc(l.checkpoint_count)}</div></details></article>`;
      })
      .join("");

    out.innerHTML = `
      <div class="banner ${problems.length ? "bad" : "ok"}">
        ${
          problems.length
            ? "<strong>Verification FAILED:</strong><ul>" +
              problems.map((p) => `<li>${esc(p)}</li>`).join("") +
              "</ul>"
            : `<strong>PASS · ${receiptCount} receipts verified.</strong> Every link matches the public record on Stellar testnet.`
        }
        <details><summary>Verification details</summary>Chain head <code>${esc(head)}</code> <button type="button" class="copybtn" id="copy-head" aria-label="Copy chain head hash">Copy</button></details>
      </div>
      ${feature}
      <h3 id="explorer">Payments (${latchCount})</h3>
      <p class="rates-caption">XLM estimates from <a href="https://www.coingecko.com/en/coins/stellar">CoinGecko</a> · <span data-rate></span>. Test XLM has no cash value.</p>
      <div class="latches">${latchCards}</div>
      <h3 id="receipts">Receipt history</h3>
      <div class="chain">${chainNodes.join("")}</div>
      <details><summary>Technical receipt data</summary>
      <div class="tablewrap"><table><caption>Receipts</caption>
      <tr><th scope="col">#</th><th scope="col">latch</th><th scope="col">kind</th><th scope="col">milestone</th><th scope="col">worker bps</th><th scope="col">submitted hash</th><th scope="col">receipt hash</th><th scope="col">time</th></tr>
      ${rows.join("")}</table></div></details>`;
    showEstimate();
    if (selected) {
      if (!location.hash && window.scrollY < 16)
        $("proof-link").scrollIntoView({ block: "center" });
      $("compare").onclick = () => {
        $("expected").value = selected;
        $("comparison").replaceChildren();
        $("file-check").open = true;
        $("file-input").focus();
        $("file-check").scrollIntoView({ block: "center" });
      };
      $("share-proof").onclick = async (e) => {
        const button = e.currentTarget;
        try {
          await navigator.clipboard.writeText(
            location.origin + location.pathname + "?receipt=" + requested,
          );
          button.textContent = "Link copied";
        } catch {
          button.textContent = "Copy the URL from your browser";
        }
      };
    }
    const copyBtn = $("copy-head");
    if (copyBtn)
      copyBtn.onclick = () =>
        navigator.clipboard &&
        navigator.clipboard.writeText(head).then(() => {
          copyBtn.textContent = "Copied";
        });
  } catch (e) {
    out.innerHTML = `<div class="banner bad"><strong>Couldn’t verify the record.</strong> ${esc(e.message)}</div>`;
  } finally {
    btn.disabled = false;
    document.querySelectorAll("#settings input").forEach((input) => (input.disabled = false));
  }
}

$("verify").onclick = verify;
verify();
// --- Unsigned builders (never submit) ---
const parseXlmToStroops = (s) => {
  const m = /^(\d+)(?:\.(\d{1,7}))?$/.exec(String(s).trim());
  if (!m) throw new Error("amount must be a decimal with at most 7 places");
  return BigInt(m[1]) * 10000000n + BigInt((m[2] || "").padEnd(7, "0"));
};

$("c-build").onclick = async () => {
  const out = $("c-out");
  try {
    const worker = $("c-worker").value.trim();
    if (!/^G[A-Z2-7]{55}$/.test(worker))
      throw new Error("worker must be a 56-char G… account strkey");
    const token = $("c-token").value.trim();
    if (!/^C[A-Z2-7]{55}$/.test(token)) throw new Error("token must be a 56-char C… SAC strkey");
    const stroops = parseXlmToStroops($("c-amount").value);
    if (stroops <= 0n) throw new Error("amount must be positive");
    const seconds = Math.round(Number($("c-days").value) * 86400);
    if (!Number.isSafeInteger(seconds) || seconds < 1)
      throw new Error("Choose a deadline at least one second in the future.");
    const inner = await crypto.subtle.digest(
      "SHA-256",
      new TextEncoder().encode($("c-deliverable").value),
    );
    const commitment = await sha256Hex(inner);
    const deadline = Math.floor(Date.now() / 1000) + seconds;
    const preview = {
      unsigned_preview_only: true,
      network: "Stellar testnet",
      contract: $("contract").value.trim(),
      method: "create_latch",
      args: {
        funder: "<your funder address — signs in wallet>",
        worker,
        token:
          token +
          (token === NATIVE_SAC
            ? " (native XLM SAC)"
            : " (custom SAC — e.g. testnet USDC; funder needs the asset + trustline)"),
        amount_stroops: stroops.toString(),
        amount_units_7dec: fmtAmount(stroops),
        proof_commitment: commitment,
        deadline_unix: deadline,
        deadline_iso: new Date(deadline * 1000).toISOString(),
        arbiter: null,
      },
      note: "Not signed, not submitted. Share only the outer commitment before funding.",
    };
    out.innerHTML = `<div class="banner warn"><strong>Unsigned preview — nothing sent.</strong></div><pre>${esc(JSON.stringify(preview, null, 2))}</pre>`;
  } catch (e) {
    out.innerHTML = `<div class="banner bad"><strong>Preview failed:</strong> ${esc(e.message)}</div>`;
  }
};

$("p-build").onclick = async () => {
  const out = $("p-out");
  const btn = $("p-build");
  btn.disabled = true;
  try {
    const worker = $("p-worker").value.trim();
    if (!/^G[A-Z2-7]{55}$/.test(worker))
      throw new Error("worker must be a 56-char G… account strkey");
    const job = $("p-latch").value.trim();
    const index = $("p-milestone").value.trim();
    if (!/^\d+$/.test(job) || BigInt(job) > 18446744073709551615n)
      throw new Error("Enter a valid job ID.");
    if (!/^\d+$/.test(index) || Number(index) > 9)
      throw new Error("Milestone index must be 0–9.");
    const latchId = BigInt(job);
    const milestone = Number(index);
    const contractId = $("contract").value.trim();
    if (!/^C[A-Z2-7]{55}$/.test(contractId))
      throw new Error("contract ID must be a 56-char C… strkey");
    const proofHashHex = await sha256Text($("p-deliverable").value);
    const proofHash = Uint8Array.from(proofHashHex.match(/../g).map((h) => parseInt(h, 16)));
    const server = new StellarSdk.rpc.Server($("rpc").value.trim());
    const account = await server.getAccount(worker);
    const contract = new StellarSdk.Contract(contractId);
    const tx = new StellarSdk.TransactionBuilder(account, {
      fee: "100000",
      networkPassphrase: StellarSdk.Networks.TESTNET,
    })
      .addOperation(
        contract.call(
          "submit_proof",
          StellarSdk.nativeToScVal(worker, { type: "address" }),
          StellarSdk.nativeToScVal(latchId, { type: "u64" }),
          StellarSdk.nativeToScVal(milestone, { type: "u32" }),
          StellarSdk.nativeToScVal(proofHash, { type: "bytes" }),
        ),
      )
      .setTimeout(300)
      .build();
    out.innerHTML = `<div class="banner warn"><strong>Unsigned XDR — not signed, not submitted.</strong>
      Proof hash <code>${esc(proofHashHex)}</code>. The contract hashes these raw bytes and checks the result against
      the milestone commitment. Simulate/sign in your own wallet tooling (testnet) if you choose.</div>
      <pre>${esc(tx.toXDR())}</pre>`;
  } catch (e) {
    out.innerHTML = `<div class="banner bad"><strong>XDR build failed (nothing sent):</strong> ${esc(e.message)}</div>`;
  } finally {
    btn.disabled = false;
  }
};

$("settings").oninput = () => {
  $("out").textContent = "Settings changed. Choose Check again to verify this record.";
};

function openFileCheck() {
  if (location.hash === "#file-check") $("file-check").open = true;
}
openFileCheck();
window.addEventListener("hashchange", openFileCheck);
for (const id of ["expected", "file-input"]) {
  $(id).oninput = () => $("comparison").replaceChildren();
}
$("hash-file").onclick = async () => {
  const out = $("comparison");
  const file = $("file-input").files[0];
  const expected = $("expected").value.trim().toLowerCase();
  if (!file) return (out.textContent = "Select a file first.");
  if (expected && !/^[0-9a-f]{64}$/.test(expected))
    return (out.textContent = "Enter all 64 hexadecimal characters from the proof receipt.");
  try {
    $("hash-file").disabled = true;
    const inner = await crypto.subtle.digest("SHA-256", await file.arrayBuffer());
    const outer = await sha256Hex(inner);
    if ($("file-input").files[0] !== file || $("expected").value.trim().toLowerCase() !== expected)
      return;
    const mismatch = expected && hex(inner) !== expected;
    const message = !expected
      ? "Public commitment"
      : mismatch
        ? "File does not match the submitted hash"
        : "File matches the submitted hash";
    out.innerHTML = `<div class="banner ${mismatch ? "bad" : ""}"><strong>${message}</strong><br>Share this commitment before funding<br><code>${outer}</code></div>`;
  } catch {
    out.textContent = "Could not read the file. Try a smaller file in a secure browser context.";
  } finally {
    $("hash-file").disabled = false;
  }
};
