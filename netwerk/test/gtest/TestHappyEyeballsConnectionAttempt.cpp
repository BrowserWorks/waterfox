/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "gtest/gtest.h"

#include "ConnectionHandle.h"
#include "HappyEyeballsConnectionAttempt.h"
#include "HappyEyeballsTransaction.h"
#include "HttpConnectionBase.h"
#include "HttpTrafficAnalyzer.h"
#include "ZeroRttHandle.h"
#include "mozilla/net/ClassOfService.h"
#include "mozilla/net/DNS.h"
#include "nsHttpConnectionInfo.h"
#include "nsHttpRequestHead.h"
#include "nsHttpTransaction.h"
#include "nsIHttpProtocolHandler.h"
#include "nsISocketTransportService.h"
#include "nsServiceManagerUtils.h"
#include "nsSocketTransportService2.h"
#include "nsThreadUtils.h"

namespace mozilla::net {
namespace {

// Use the H2 adoption path so the real transaction keeps the test handle.
class FakeHttpConnection final : public HttpConnectionBase {
 public:
  NS_DECL_THREADSAFE_ISUPPORTS

  bool UsingSpdy() override { return true; }
  bool UsingHttp3() override { return false; }
  [[nodiscard]] nsresult Activate(nsAHttpTransaction*, uint32_t,
                                  int32_t) override {
    return NS_OK;
  }
  void Close(nsresult, bool) override {}
  bool CanReuse() override { return false; }
  bool CanDirectlyActivate() override { return false; }
  void DontReuse() override {}
  nsAHttpTransaction* Transaction() override { return nullptr; }
  void CloseTransaction(nsAHttpTransaction*, nsresult, bool) override {}
  [[nodiscard]] nsresult OnHeadersAvailable(nsAHttpTransaction*,
                                            nsHttpRequestHead*,
                                            nsHttpResponseHead*,
                                            bool*) override {
    return NS_OK;
  }
  [[nodiscard]] nsresult TakeTransport(nsISocketTransport**,
                                       nsIAsyncInputStream**,
                                       nsIAsyncOutputStream**) override {
    return NS_ERROR_NOT_IMPLEMENTED;
  }
  void PrintDiagnostics(nsCString&) override {}
  bool TestJoinConnection(const nsACString&, int32_t) override { return false; }
  bool JoinConnection(const nsACString&, int32_t) override { return false; }
  void GetTLSSocketControl(nsITLSSocketControl** aResult) override {
    *aResult = nullptr;
  }
  [[nodiscard]] nsresult ResumeSend() override { return NS_OK; }
  [[nodiscard]] nsresult ResumeRecv() override { return NS_OK; }
  [[nodiscard]] nsresult ForceSend() override { return NS_OK; }
  [[nodiscard]] nsresult ForceRecv() override { return NS_OK; }
  HttpVersion Version() override { return HttpVersion::v2_0; }
  bool LastTransactionExpectedNoContent() override { return false; }
  void SetLastTransactionExpectedNoContent(bool) override {}
  int64_t BytesWritten() override { return 0; }
  bool IsPersistent() override { return true; }
  bool IsReused() override { return false; }
  [[nodiscard]] nsresult PushBack(const char*, uint32_t) override {
    return NS_ERROR_NOT_IMPLEMENTED;
  }
  void SetEvent(nsresult) override {}
  nsresult GetSelfAddr(NetAddr* aAddr) override {
    *aAddr = NetAddr();
    return NS_OK;
  }
  nsresult GetPeerAddr(NetAddr* aAddr) override {
    *aAddr = NetAddr();
    return NS_OK;
  }
  bool ResolvedByTRR() override { return false; }
  nsIRequest::TRRMode EffectiveTRRMode() override {
    return nsIRequest::TRR_DEFAULT_MODE;
  }
  TRRSkippedReason TRRSkipReason() override {
    return nsITRRSkipReason::TRR_UNSET;
  }
  bool GetEchConfigUsed() override { return false; }
  PRIntervalTime LastWriteTime() override { return 0; }
  [[nodiscard]] nsresult CreateTunnelStream(nsAHttpTransaction*,
                                            HttpConnectionBase**,
                                            bool) override {
    return NS_ERROR_NOT_IMPLEMENTED;
  }

 private:
  ~FakeHttpConnection() = default;
};

NS_IMPL_ISUPPORTS(FakeHttpConnection, nsISupportsWeakReference)

enum class CleanupPath { Winner, RealTxnGone };

static void CheckLateLoser(CleanupPath aPath) {
  RefPtr<nsHttpConnectionInfo> ci = new nsHttpConnectionInfo(
      "127.0.0.1"_ns, 443, ""_ns, ""_ns, nullptr, OriginAttributes(),
      /*endToEndSSL*/ true);
  nsHttpRequestHead reqHead;
  reqHead.SetMethod("GET"_ns);
  reqHead.SetVersion(HttpVersion::v1_1);
  reqHead.SetRequestURI("/"_ns);
  RefPtr<nsHttpTransaction> trans = new nsHttpTransaction();
  nsresult rv = trans->Init(
      NS_HTTP_USE_HAPPY_EYEBALLS, ci, &reqHead, /*reqBody*/ nullptr,
      /*reqContentLength*/ 0, /*reqBodyIncludesHeaders*/ false,
      /*target*/ gSocketTransportService, /*callbacks*/ nullptr,
      /*eventsink*/ nullptr, /*browserId*/ 0, HttpTrafficCategory::eInvalid,
      /*requestContext*/ nullptr, ClassOfService(), /*initialRwin*/ 0,
      /*responseTimeoutEnabled*/ false, /*channelId*/ 0,
      /*transactionObserver*/ nullptr, nsILoadInfo::IPAddressSpace::Unknown,
      LNAPerms{});
  ASSERT_EQ(NS_OK, rv);

  RefPtr<HappyEyeballsConnectionAttempt> attempt =
      new HappyEyeballsConnectionAttempt(ci, trans, /*caps*/ 0,
                                         /*speculative*/ false,
                                         /*urgentStart*/ false);
  RefPtr<ZeroRttHandle> handle = new ZeroRttHandle(attempt);
  auto makeRacer = [&]() {
    RefPtr<HappyEyeballsTransaction> racer =
        new HappyEyeballsTransaction(ci, nullptr, /*caps*/ 0, /*browserId*/ 0,
                                     nullptr, nullptr, nullptr, handle);
    racer->Request0RttStreamOffset() = Some<uint64_t>(0);
    return racer;
  };
  auto first = makeRacer();
  auto loser = makeRacer();

  RefPtr<ConnectionHandle> winnerHandle;
  if (aPath == CleanupPath::Winner) {
    RefPtr<FakeHttpConnection> conn = new FakeHttpConnection();
    winnerHandle = new ConnectionHandle(conn);
    first->SetConnection(winnerHandle);
  } else {
    trans->Close(NS_ERROR_ABORT);
  }

  using State = HappyEyeballsTransaction::State;
  rv = first->Finish0RTT(/*aRestart*/ false, /*aAlpnChanged*/ false);
  EXPECT_EQ(NS_OK, rv);
  EXPECT_EQ(aPath == CleanupPath::Winner, handle->HadWinner());
  EXPECT_EQ(aPath == CleanupPath::Winner ? State::Adopted : State::Closed,
            first->GetState());
  EXPECT_EQ(nullptr, handle->RealTxn());

  // Bug 2051776: cleanup clears the winner pointer on both paths. A late
  // Finish0RTT must neither assert nor close the losing racer.
  rv = loser->Finish0RTT(/*aRestart*/ false, /*aAlpnChanged*/ false);
  EXPECT_EQ(NS_OK, rv);
  EXPECT_EQ(State::Racing, loser->GetState());
  EXPECT_EQ(aPath == CleanupPath::RealTxnGone, trans->Closed());

  if (winnerHandle) {
    trans->SetConnection(nullptr);
    winnerHandle->Reset();  // Do not reclaim the fake connection.
  }
}

static void RunLateLoserTest(CleanupPath aPath) {
  nsCOMPtr<nsIHttpProtocolHandler> http =
      do_GetService("@mozilla.org/network/protocol;1?name=http");
  ASSERT_TRUE(http);
  nsCOMPtr<nsIEventTarget> sts = gSocketTransportService;
  ASSERT_TRUE(sts);
  nsresult rv = NS_DispatchAndSpinEventLoopUntilComplete(
      "TestHappyEyeballs"_ns, sts,
      NS_NewRunnableFunction("TestHappyEyeballs",
                             [aPath]() { CheckLateLoser(aPath); }));
  ASSERT_EQ(NS_OK, rv);
}

TEST(HappyEyeballsConnectionAttempt, ZeroRttLateLoserFinish0RTTAfterWinner)
{
  RunLateLoserTest(CleanupPath::Winner);
}

TEST(HappyEyeballsConnectionAttempt, ZeroRttLateLoserFinish0RTTAfterRealTxnGone)
{
  RunLateLoserTest(CleanupPath::RealTxnGone);
}

}  // namespace
}  // namespace mozilla::net
