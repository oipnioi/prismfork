// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockLaunchTask.h"

#include "bedrock/BedrockInstance.h"
#include "bedrock/BedrockLaunch.h"
#include "bedrock/BedrockProcessWatch.h"

std::unique_ptr<BedrockLaunchTask> BedrockLaunchTask::create(BedrockInstance* inst)
{
    auto task = std::unique_ptr<BedrockLaunchTask>(new BedrockLaunchTask(inst));
    task->init();
    task->appendStep(makeShared<BedrockLaunch>(task.get()));
    task->appendStep(makeShared<BedrockProcessWatch>(task.get()));
    return task;
}

BedrockLaunchTask::BedrockLaunchTask(BedrockInstance* instance)
    : LaunchTask(static_cast<BaseInstance*>(instance)), m_bedrockInstance(instance)
{}
