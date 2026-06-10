/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "gtest/gtest.h"
#include "mozilla/ContentClassifierService.h"
#include "mozilla/ScopeExit.h"

using namespace mozilla;

TEST(AdEnginePublication, IndependentImmutableSnapshots)
{
  RefPtr<ContentClassifierService> service =
      ContentClassifierService::GetForAdBlocking();
  ASSERT_TRUE(service);
  auto previous = service->GetAdBlockingEngineSnapshot();
  RefPtr<ContentClassifierEngine> first = new ContentClassifierEngine();
  RefPtr<ContentClassifierEngine> second = new ContentClassifierEngine();
  uint64_t firstGeneration = 0;
  uint64_t secondGeneration = 0;
  auto cleanup = MakeScopeExit([&] {
    service->UnpublishAdBlockingEngine(first, firstGeneration);
    service->UnpublishAdBlockingEngine(second, secondGeneration);
    if (previous.mEngine) {
      uint64_t generation;
      service->PublishAdBlockingEngine(previous.mEngine, &generation);
    }
  });

  nsTArray<nsCString> rules{"||ads.example^"_ns};
  ASSERT_EQ(first->InitFromRules(rules), NS_OK);
  EXPECT_EQ(service->PublishAdBlockingEngine(first, &firstGeneration),
            NS_ERROR_NOT_INITIALIZED);
  ASSERT_EQ(first->UseResources("[]"_ns), NS_OK);
  ASSERT_EQ(service->PublishAdBlockingEngine(first, &firstGeneration), NS_OK);
  EXPECT_EQ(first->InitFromRules(rules), NS_ERROR_NOT_AVAILABLE);
  EXPECT_EQ(first->UseResources("[]"_ns), NS_ERROR_NOT_AVAILABLE);

  ASSERT_EQ(second->InitFromRules(rules), NS_OK);
  ASSERT_EQ(second->UseResources("[]"_ns), NS_OK);
  ASSERT_EQ(service->PublishAdBlockingEngine(second, &secondGeneration), NS_OK);
  EXPECT_GT(secondGeneration, firstGeneration);
  service->UnpublishAdBlockingEngine(first, firstGeneration);
  service->UnpublishAdBlockingEngine(second, firstGeneration);
  auto current = service->GetAdBlockingEngineSnapshot();
  EXPECT_EQ(current.mEngine, second);
  EXPECT_EQ(current.mGeneration, secondGeneration);
}
