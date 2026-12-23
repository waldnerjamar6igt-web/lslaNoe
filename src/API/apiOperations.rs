// API 层对外操作契约。
//
// CLI 前端与 Shell 指令调度器可以只依赖本 trait，而不关心底层端口的具体类型；
// apiService 是它的标准实现。两个便捷入口把"解析 + 执行"收敛成一次调用，
// 两种操作方式只在解析入口上不同，执行语义完全一致。

use super::apiRequest;
use super::apiResponse;
use super::apiResult;
use super::commandParser;

pub trait apiOperations {
    /* 唯一必须实现的执行入口：接收统一请求，返回统一响应或稳定错误。 */
    fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse>;

    /* CLI 模式：argv 数组（不含程序名）→ 解析 → 执行。 */
    fn executeCliArgs(&mut self, args: &[String]) -> apiResult<apiResponse> {
        let request = commandParser::parseCliArgs(args)?;
        self.execute(request)
    }

    /* Shell 指令模式：单行命令文本 → 分词解析 → 执行。 */
    fn executeShellLine(&mut self, line: &str) -> apiResult<apiResponse> {
        let request = commandParser::parseShellLine(line)?;
        self.execute(request)
    }
}
