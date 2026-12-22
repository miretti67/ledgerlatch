// Read-only RPC requests. Never retry a wallet or transaction submission.
async function readWithRetry(read) {
  for (let attempt = 0; ; attempt++) {
    try {
      return await read();
    } catch (error) {
      const transient =
        /queue full|retry later|too many requests|429|502|503|504|timeout|network error/i;
      if (attempt >= 3 || !transient.test(error.message)) throw error;
      await new Promise((resolve) => setTimeout(resolve, 600 * 2 ** attempt + Math.random() * 250));
    }
  }
}
function readContract(server, contractId, account, method, ...args) {
  return readWithRetry(async () => {
    // Each independent simulation starts from the same funded account sequence.
    const source = new StellarSdk.Account(account.accountId(), account.sequenceNumber());
    const tx = new StellarSdk.TransactionBuilder(source, {
      fee: "100",
      networkPassphrase: StellarSdk.Networks.TESTNET,
    })
      .addOperation(new StellarSdk.Contract(contractId).call(method, ...args))
      .setTimeout(30)
      .build();
    const sim = await server.simulateTransaction(tx);
    if (StellarSdk.rpc.Api.isSimulationError(sim)) throw new Error(method + ": " + sim.error);
    return StellarSdk.scValToNative(sim.result.retval);
  });
}
