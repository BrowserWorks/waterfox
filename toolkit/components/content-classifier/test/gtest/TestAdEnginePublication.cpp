/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "gtest/gtest.h"
#include "mozilla/ContentClassifierService.h"
#include "mozilla/ScopeExit.h"

using namespace mozilla;

TEST(AdEnginePublication, ClonePreservesFeature)
{
  ASSERT_EQ(ContentClassifierEngine::InitializeDomainResolver(), NS_OK);
  const auto features = ContentClassifierService::GetFeatures();
  ASSERT_FALSE(features.IsEmpty());
  RefPtr<ContentClassifierEngine> engine =
      new ContentClassifierEngine(features[0]);
  nsTArray<nsCString> rules{"||ads.example^"_ns};
  ASSERT_EQ(engine->InitFromRules(rules), NS_OK);
  RefPtr<ContentClassifierEngine> clone = engine->CloneRules();
  ASSERT_TRUE(clone);
  EXPECT_EQ(&clone->Feature(), &engine->Feature());
}

TEST(AdEnginePublication, IndependentImmutableSnapshots)
{
  RefPtr<ContentClassifierService> service =
      ContentClassifierService::GetForAdBlocking();
  ASSERT_TRUE(service);
  auto previous = service->GetAdBlockingEngineSnapshot();
  RefPtr<ContentClassifierEngine> first = new ContentClassifierEngine();
  RefPtr<ContentClassifierEngine> second;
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

  second = first->CloneRules();
  ASSERT_TRUE(second);
  EXPECT_EQ(service->PublishAdBlockingEngine(second, &secondGeneration),
            NS_ERROR_NOT_INITIALIZED);
  EXPECT_EQ(service->GetAdBlockingEngineSnapshot().mEngine, first);
  ASSERT_EQ(second->UseResources("[]"_ns), NS_OK);
  ASSERT_EQ(service->PublishAdBlockingEngine(second, &secondGeneration), NS_OK);
  EXPECT_GT(secondGeneration, firstGeneration);
  service->UnpublishAdBlockingEngine(first, firstGeneration);
  service->UnpublishAdBlockingEngine(second, firstGeneration);
  auto current = service->GetAdBlockingEngineSnapshot();
  EXPECT_EQ(current.mEngine, second);
  EXPECT_EQ(current.mGeneration, secondGeneration);
}
